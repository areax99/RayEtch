//! RayEtch application state and document actions.

use crate::i18n::{tr, trf};
use crate::gcode::{self, Job, JobOptions, StartFrom};
use crate::laser::{Cmd, Ev, Laser};
use crate::model::*;
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Line,
    Rect,
    Ellipse,
    Polygon,
    Triangle,
    Pentagon,
    Octagon,
    Star,
    DualStar,
    Text,
    /// "Crea codice a barre": drag a box for a new bar code (BarCodeTool, SetEditMode 16)
    Barcode,
    /// "Ritaglia" (scissors): click a piece of an outline between crossings to cut it away
    Trim,
    /// "Modifica nodi": move, add and remove the points of an outline
    Nodes,
    /// "Selezione distorsione / deformazione": bend the selection with 4 or 16 points
    Warp,
    /// "Genera cerchio tangente": a circle touching two lines
    Tangent,
    /// "Rotazione / scala a due punti"
    TwoPoint,
    Measure,
    PositionLaser,
    Tabs,
    /// "Imposta il punto iniziale della forma" (picture 43)
    StartPoint,
    /// "Arrotonda angoli" (picture 42)
    Fillet,
}

/// The shapes in the tool bar's shapes menu, in the original's order
/// (MainWindow::on_actionTriangle/Pentagon/Octagon/Star/DualStar_triggered 0x100c532a0..0x100c533a4).
pub const SHAPE_TOOLS: [Tool; 8] = [Tool::Rect, Tool::Ellipse, Tool::Triangle, Tool::Pentagon, Tool::Polygon, Tool::Octagon, Tool::Star, Tool::DualStar];

impl Tool {
    /// Fixed number of sides for the triangle, pentagon and octagon tools.
    pub fn fixed_sides(self) -> Option<u32> {
        match self {
            Tool::Triangle => Some(3),
            Tool::Pentagon => Some(5),
            Tool::Octagon => Some(8),
            _ => None,
        }
    }
    /// A regular polygon drawn in a dragged box (PolygonTool 0x100757654).
    pub fn is_ngon(self) -> bool {
        self == Tool::Polygon || self.fixed_sides().is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RightTab {
    Laser,
    /// "Libreria dei materiali" (CutLibraryWidget), beside Laser as in the original
    Library,
    Move,
    Console,
    Shape,
    /// "Testo variabile" (VariableTextWidget): the counter and the CSV merge file
    VarText,
    /// Telecamere/Sovrapposizioni
    Cameras,
    /// Telecamera Stampa e taglia (Labs)
    CameraPnc,
    /// Elenco file (LaserFilesWidget)
    Files,
    Macros,
}

pub enum Drag {
    None,
    Move { start: P2, orig: Vec<Shape> },
    Scale { handle: usize, orig: Vec<Shape>, bbox: BBox },
    /// Shift + a corner handle: turn the selection about its centre (SelectionTool::Update 0x10077784c).
    /// `start` is the pointer's angle from `pivot` when the drag began, `deg` the turn shown so far.
    Rotate { orig: Vec<Shape>, pivot: P2, start: f64, deg: f64 },
    Rubber { start: P2 },
    Create { start: P2 },
}

pub struct View {
    /// pixels per mm
    pub zoom: f32,
    /// screen offset of world (0,0) from the canvas top-left, Y grows down on screen
    pub offset: egui::Vec2,
    pub fit_pending: bool,
    pub auto_fit: bool,
    pub last_area: egui::Vec2,
}

pub struct ScreenshotState {
    pub path: PathBuf,
    pub frames: u32,
    pub requested: bool,
    pub image: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

pub use crate::preview::Preview;

/// "Dimensione del font" (Impostazioni > Schermo): text scale for each slider step.
pub const FONT_SCALES: [f32; 5] = [1.0, 1.1, 1.2, 1.35, 1.5];
/// Size of window titles (egui's Heading), points: the body text's size plus a little, so title
/// bars are as low as the original's (RayEtch's own value).
pub const WINDOW_TITLE_SIZE: f32 = 14.0;
/// egui's own fade time, back when "Riduci il movimento" is off.
pub const DEFAULT_ANIMATION_S: f32 = 1.0 / 12.0;
/// Smallest screen (points) the main window fits on comfortably (estimated from its panels).
pub const MIN_SCREEN: [f32; 2] = [1280.0, 760.0];
/// Wait before trying the next port after one gave no answer (estimated).
pub const AUTOCONNECT_NEXT: Duration = Duration::from_millis(300);
/// Wait after a full round of ports found no laser (estimated).
pub const AUTOCONNECT_RETRY: Duration = Duration::from_secs(3);
/// How long an opened port has to answer like a GRBL laser (estimated): boards that restart
/// when the port opens (ESP32 ones such as the MKS DLC32) need a few seconds to boot.
pub const AUTOCONNECT_VERIFY: Duration = Duration::from_secs(7);

pub struct AutoConnect {
    pub queue: Vec<String>,
    pub next_try: Instant,
    pub pending: bool,
    pub verified: bool,
    pub quiet: bool,
    pub verify_deadline: Option<Instant>,
}

impl Default for AutoConnect {
    fn default() -> Self {
        Self { queue: vec![], next_try: Instant::now(), pending: false, verified: false, quiet: false, verify_deadline: None }
    }
}

/// Ports to try in order: the chosen one first, else every likely serial port
/// (on macOS the /dev/cu.* call-out devices, never Bluetooth or debug consoles).
/// Ports never tried, as in Connection_Serial::AvailablePorts (called by ConnectionPossible 0x1005a9164): macOS system ports.
pub const EXCLUDED_PORTS: [&str; 3] = ["cu.wlan-debug", "cu.debug-console", "cu.Bluetooth-Incoming-Port"];

/// Extra ports listed one per line in PortExclude.txt in the settings folder.
fn excluded_by_file(name: &str) -> bool {
    let Some(dir) = crate::i18n::settings_folder() else { return false };
    std::fs::read_to_string(dir.join("PortExclude.txt"))
        .map(|t| t.lines().any(|l| l.trim() == name))
        .unwrap_or(false)
}

/// Ports never tried even when the system lists them as USB (the person's PortExclude.txt and
/// the macOS system ports).
fn auto_port_excluded(p: &str) -> bool {
    let name = p.rsplit('/').next().unwrap_or(p);
    EXCLUDED_PORTS.iter().any(|e| name == *e) || excluded_by_file(name)
}

pub fn auto_port_order(chosen: &str, ports: &[String]) -> Vec<String> {
    if !chosen.is_empty() {
        return vec![chosen.to_string()];
    }
    let skip = |p: &str| {
        let l = p.to_ascii_lowercase();
        let name = p.rsplit('/').next().unwrap_or(p);
        EXCLUDED_PORTS.iter().any(|e| name == *e) || excluded_by_file(name)
            || l.contains("bluetooth") || l.contains("airpods")
            || (cfg!(target_os = "macos") && l.starts_with("/dev/tty."))
    };
    // Only USB serial adapters are tried (cf. IsCandidatePort 0x1005a85e4): a Bluetooth
    // speaker's port (cu.JBLCharge3…) can hang when opened. Windows COM names say nothing, so all are kept.
    let usb_like = |p: &str| {
        let l = p.to_ascii_lowercase();
        cfg!(windows) || l.contains("usb") || l.contains("acm") || l.contains("wch") || l.contains("serial")
    };
    ports.iter().filter(|p| !skip(p) && usb_like(p)).cloned().collect()
}

pub struct RayEtch {
    pub doc: Document,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub undo: Vec<Document>,
    pub redo: Vec<Document>,
    pub last_checkpoint_frame: u64,
    pub selection: Vec<u64>,
    pub tool: Tool,
    pub view: View,
    pub drag: Drag,
    pub line_pts: Vec<P2>,
    pub cursor_world: Option<P2>,
    pub clipboard: Vec<Shape>,
    /// text waiting to go on the system clipboard (Usa appunti di sistema)
    pub clip_out: Option<String>,
    /// whether the window is in front, for "Ignora il pulsante Avvio..."
    pub window_focused: bool,
    /// the screen-size check ran (Esegui controlli delle dimensioni dello schermo)
    pub screen_checked: bool,
    /// the bottom bar's Sposta / Dimensione / Ruota switches: what the mouse may do
    pub edit_switches: [bool; 3],
    /// the job checklist being ticked before a start (device: lista di controllo lavori)
    pub checklist: Option<Vec<bool>>,
    /// the device window's open tab, picked scan-offset row and checklist being edited
    pub device_tab: usize,
    pub scan_row: Option<usize>,
    pub checklist_text: Option<String>,
    /// Linux: a port the system refused, offered to be opened up; ports put off with "Più tardi";
    /// and the password request running in the background
    pub port_denied: Option<String>,
    pub port_access_later: Vec<String>,
    pub port_access_job: Option<std::sync::Arc<std::sync::Mutex<Option<Result<(), String>>>>>,
    /// the Modifica testo window: the text shape and the words being edited
    pub text_edit: Option<(u64, String)>,
    /// The open "Proprietà codice a barre" window.
    pub barcode_dialog: Option<crate::barcode::Dialog>,
    /// A Modifica-menu tool window (close with tolerance, optimise, circles, trace, adjust...).
    pub edit_dialog: Option<crate::editops::EditDialog>,
    /// "Mostra forme nel livello corrente": (layer, until this time in seconds).
    pub flash: Option<(usize, f64)>,
    /// "Annulla cronologia": the undo history window is open.
    pub show_undo_history: bool,
    /// "Mostra note" and "Modifica tasti di scelta rapida" windows.
    pub show_notes: bool,
    pub show_shortcuts: bool,
    /// The recent lists changed: the macOS menu bar is rebuilt.
    pub menu_dirty: bool,
    /// Strumenti: node editing, a warp in progress, the tangent circle's lines, the slot window.
    pub node_edit: crate::toolsmenu::NodeEdit,
    pub warp: Option<crate::toolsmenu::Warp>,
    pub tangent: crate::toolsmenu::Tangent,
    pub slot_dialog: Option<crate::toolsmenu::SlotDialog>,
    /// Ridimensiona le fessure: the side under the pointer (its ends, length, pointer position),
    /// drawn over the shapes
    /// Where the drawing area is on screen (the canvas sets it each frame)
    pub canvas_rect: Option<eframe::egui::Rect>,
    pub slot_hover: Option<(crate::model::P2, crate::model::P2, f64, eframe::egui::Pos2)>,
    /// the Ridimensiona le fessure numbers last used, for the next time it opens
    pub slot_last: crate::toolsmenu::SlotDialog,
    /// Organizza: the two-point tool's points, an arrange window (arrays, nesting).
    pub two_point: crate::organize::TwoPoint,
    pub arrange_dialog: Option<crate::organize::ArrangeDialog>,
    /// Incorporamento (nesting.rs): its window's choices while open, and a true nest searching
    pub nest_dialog: Option<crate::nesting::NestDialog>,
    pub nest_job: Option<crate::nesting::NestJob>,
    /// "Esporta": the format chosen while its window is open (export.rs)
    pub export_choice: Option<crate::export::Format>,
    /// the "Sposta" button's menu is open (picture 33)
    pub move_menu_open: bool,
    /// Strumenti laser: Stampa e taglia targets, and the rotary, taper and camera windows
    pub pnc: crate::lasertools::PrintCut,
    pub rotary_dialog: Option<crate::lasertools::Rotary>,
    pub taper_dialog: Option<crate::lasertools::TaperDialog>,
    /// Telecamere/Sovrapposizioni and Telecamera Stampa e taglia
    pub camera: crate::camera::CameraState,
    pub macros: crate::macros::Macros,
    /// File › Pacchetti and Carica preferenze di backup windows
    pub bundles: crate::bundles::BundleUi,
    /// Elenco file
    pub files: crate::filelist::FileList,
    /// Strumenti laser › Prova messa a fuoco, Trova centro, Impostazioni macchina
    pub focus_test: Option<crate::lasertest::FocusTest>,
    pub center_finder: Option<crate::machine_tools::CenterFinder>,
    pub machine_settings: Option<crate::machine_tools::MachineSettings>,
    /// Strumenti Web › Gestisci strumenti utente: the list being edited
    pub web_tools_edit: Option<(Vec<crate::webtools::UserTool>, Option<usize>)>,
    /// a web tool waiting for its third-party notice to be accepted
    pub web_notice: Option<crate::webview::Spec>,
    /// to wake the window when a tool window downloads something
    pub repaint_ctx: Option<egui::Context>,
    pub current_layer: usize,
    pub selected_row: Option<usize>,
    /// Traccia immagine asked for this picture: its window opens at the next frame.
    pub trace_request: Option<u64>,
    /// Libreria artistica: the open libraries and the panel's state
    pub art: crate::artlib::ArtState,
    /// The canvas selection the layer list last followed: when it changes, the row of the last
    /// selected object's layer is selected (the person's request).
    pub row_follows: Vec<u64>,
    pub right_tab: RightTab,
    /// Width of the right options panel (drag its left edge); remembered in panel_width.json.
    pub right_width: f32,
    /// Set by Finestra > Reimposta disposizione predefinita: next frame forces the default width.
    pub reset_layout: bool,
    /// the first moments after start were checked for a held Shift
    pub start_shift_checked: bool,
    pub job_opts: JobOptions,
    pub laser: Laser,
    pub connected: Option<String>,
    pub autocon: AutoConnect,
    pub ports: Vec<String>,
    pub port_sel: String,
    pub machine_state: String,
    pub head_pos: Option<P2>,
    pub job_progress: Option<(usize, usize)>,
    /// the running job's clock: when it started, its estimated length (s), the pauses so far
    pub job_timer: Option<JobTimer>,
    pub paused: bool,
    pub console: Vec<String>,
    pub console_input: String,
    pub jog_dist: f64,
    pub jog_speed: f64,
    /// Sposta panel (the person's picture 71): Z jog, the typed target, saved positions
    pub head_z: Option<f64>,
    /// The job last sent: where its origin is in the design, how it starts, and the head's
    /// reported position when it was sent (for Posizione corrente), so the head marker can be
    /// drawn where the head really is on the design
    pub job_view: Option<(P2, crate::gcode::StartFrom, Option<P2>)>,
    pub jog_z_dist: f64,
    pub jog_z_speed: f64,
    pub goto_pos: [f64; 2],
    pub saved_positions: Vec<crate::movepanel::SavedPos>,
    pub saved_pos_sel: Option<usize>,
    pub positions_window: Option<crate::movepanel::PositionsWin>,
    pub preview: Option<Preview>,
    pub show_device: bool,
    pub show_about: bool,
    /// Guida › Segnala un problema…
    pub bug_report: Option<crate::bugreport::BugReport>,
    /// Help > Updates: the window, and the GitHub check behind it (update.rs).
    pub show_updates: bool,
    pub updates: crate::update::Checker,
    /// The daily automatic check still has to run this session.
    pub auto_update_pending: bool,
    /// The updated program to start when this one exits ("Riavvia ora").
    pub relaunch_on_exit: Option<PathBuf>,
    /// An import reading its file in the background (import_job.rs).
    pub import_job: Option<crate::import_job::ImportJob>,
    pub show_settings: bool,
    /// the general settings (Impostazioni), see prefs.rs
    pub prefs: crate::prefs::Prefs,
    /// the Impostazioni window's copy while it is open
    pub prefs_draft: Option<crate::prefs::Prefs>,
    /// the window's "check for updates" switch while it is open
    pub prefs_updates: Option<bool>,
    pub settings_tab: usize,
    /// when the last safety copy was written (seconds of app time)
    pub last_autosave: f64,
    pub measure: crate::measure::MeasureState,
    /// Device settings being edited, applied only on OK.
    pub device_draft: Option<Device>,
    pub editor_layer: Option<usize>,
    /// the editor shows one of the material test's settings (0 material, 1 text, 2 border)
    pub test_edit: Option<usize>,
    /// "Libreria dei materiali": its libraries, and the entry open in the cut editor
    pub material_lib: crate::material_lib::LibState,
    pub lib_edit: Option<usize>,
    /// The layer's settings when the editor opened, restored by Annulla.
    pub editor_orig: Option<(usize, CutSetting)>,
    /// 0 = Comune, 1 = Avanzate
    pub editor_tab: u8,
    /// Saved defaults per layer (Rendi predefinito).
    pub cut_defaults: HashMap<usize, CutSetting>,
    pub textures: HashMap<u64, egui::TextureHandle>,
    /// what each picture's texture was made from (its layer's image settings), so a change of
    /// image mode redraws it
    pub texture_keys: HashMap<u64, u64>,
    pub anchor: usize,
    pub lock_ratio: bool,
    /// Amount the Ruota box turns the selection by (QNumEdit_ValueChanged 0x100c53f38).
    pub rot_input: f64,
    pub rot_for: Vec<u64>,
    /// put the cursor in the toolbar's Testo box, all of it selected (editing a text on the canvas)
    pub focus_text_box: bool,
    /// while the Testo box is being typed in: the text shape and the cursor's character, shown on the canvas
    pub text_caret: Option<(u64, usize)>,
    /// where the cursor goes when the Testo box takes it: the clicked spot, or None for all the text selected
    pub focus_text_at: Option<usize>,
    /// the text toolbar's options for new texts (and the selected one)
    pub text_style: crate::text::TextStyle,
    /// "Radius:" under the corner tool, mm
    pub fillet_radius: f64,
    /// the left tool bar's place on screen (the node toolbar floats beside it)
    pub tools_rect: Option<egui::Rect>,
    /// a page tab being renamed: (page, name typed so far)
    pub page_rename: Option<(usize, String)>,
    /// Width/height scale boxes in % (QXY_ValueChanged 0x100c540e0: factor = value / 100).
    pub scale_pct: [f64; 2],
    pub status: String,
    pub screenshot: Option<ScreenshotState>,
    pub new_text: String,
    pub text_size: f64,
    pub text_font: String,
    pub polygon_sides: u32,
    /// The shape the shapes button in the tool bar shows (last one picked from its menu).
    pub shape_tool: Tool,
    /// manual tab being dragged: (shape index, tab index)
    pub tab_drag: Option<(usize, usize)>,
    pub shape_menu_open: bool,
    /// The tool bar's combine-objects menu, and the assistant window when open.
    pub combine_menu_open: bool,
    pub combine_assist: Option<crate::combine::CombineAssist>,
    /// The operation the combine button shows and runs on a plain click (None = the assistant).
    pub combine_current: Option<crate::combine::CombineOp>,
    /// A held press already opened a button's menu; its release is not a click.
    pub menu_hold_opened: bool,
    /// Test input played back frame by frame (RAYETCH_CLICKS).
    pub input_script: Vec<(u32, egui::Event)>,
    pub input_frame: u32,
    pub title_cache: String,
    pub system_menu: Option<crate::sysmenu::SystemMenu>,
    /// Offset dialog: its settings (kept between uses, as the original's preferences), whether it
    /// is open, the live preview and whether the selected objects overlap.
    pub offset_settings: crate::offset::OffsetSettings,
    pub offset_open: bool,
    pub offset_preview: Vec<Vec<Polyline>>,
    pub offset_overlap: bool,
    /// Laser tools → Test intervallo / Test materiale (open when Some). The interval settings are
    /// kept in the settings folder like the original's IntervalTest_* preferences.
    pub interval_test: Option<crate::lasertest::IntervalTest>,
    pub material_test: Option<crate::lasertest::MaterialTest>,
    pub material_presets: Vec<(String, crate::lasertest::MaterialTest)>,
    pub material_preset_sel: String,
    /// What waits on the "save before closing?" question (MainWindow::CloseProject).
    pub confirm: Option<PendingClose>,
    /// The person already answered: let the window close.
    pub allow_close: bool,
    /// The person's saved lasers (Periferiche) and which one is in use.
    pub device_list: crate::devices::DeviceList,
    pub device_sel: Option<usize>,
    /// The Periferiche window, open when Some.
    pub devices_ui: Option<crate::devices::DevicesUi>,
    /// The Periferiche window was closed with no laser in the list: the warning asking what to do
    pub no_device_warning: bool,
    /// A job going to a Ruida or Galvo laser: its outcome, when it comes
    pub device_job: Option<std::sync::mpsc::Receiver<String>>,
    /// Inquadra continuamente: the frame's lines, sent again each time they end
    pub frame_loop: Option<Vec<String>>,
    /// A problem found when Avvia was pressed (the job leaves the work area): asked first
    pub start_warning: Option<String>,
    /// Galvo: the live framing window
    pub live_frame: Option<crate::framing::LiveFrame>,
}

/// An action that closes the current project and waits for Salva / Non salvare / Annulla.
#[derive(Clone, Debug, PartialEq)]
pub enum PendingClose {
    Quit,
    New,
    Open(Option<PathBuf>),
}

impl RayEtch {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>) -> Self {
        let mut app = Self::create(cc, screenshot);
        // the general settings; checks start from the defaults so a run is always the same
        app.prefs = if app.screenshot.is_some() { crate::prefs::Prefs::default() } else { crate::prefs::Prefs::load() };
        app.prefs.dark_background = !crate::theme::p().light;
        crate::prefs::set_current(&app.prefs);
        app.apply_text_defaults();
        app.apply_display_prefs(&cc.egui_ctx);
        app.apply_job_defaults();
        if let Some(s) = app.prefs.saved_switches.filter(|_| app.prefs.save_move_rotate_scale_switches) {
            app.edit_switches = s;
        }
        if app.screenshot.is_none() {
            app.apply_layer_defaults();
        }
        crate::update::clean_leftovers();
        app.auto_update_pending = app.screenshot.is_none()
            && crate::i18n::load_json::<bool>("update_auto.json").unwrap_or(true)
            && crate::i18n::load_json::<u64>("update_check_day.json") != Some(crate::update::today());
        // start with the default laser from Periferiche; a single laser is chosen by itself
        if let Some(i) = app.device_list.default.or((app.device_list.devices.len() == 1).then_some(0)) {
            app.use_device(i);
        }
        // the first time, with no laser yet, the Periferiche window opens by itself (the LightBurn
        // guide "Find My Laser": "the Devices window will open automatically")
        if app.screenshot.is_none() && app.device_list.devices.is_empty() {
            app.open_devices();
        }
        // test hook: show the save question at start (for --screenshot checks)
        if std::env::var_os("RAYETCH_SHOW_SAVE_PROMPT").is_some() {
            app.confirm = Some(PendingClose::Quit);
        }
        // RAYETCH_OPEN=settings,device,about (for testing) opens those windows at start
        if let Ok(v) = std::env::var("RAYETCH_OPEN") {
            app.show_settings = v.contains("settings");
            // settings,tab3: open Impostazioni on its fourth tab (for testing)
            if let Some(t) = v.split(',').find_map(|w| w.strip_prefix("tab")).and_then(|n| n.parse::<usize>().ok()) {
                app.settings_tab = t;
                app.device_tab = t;
            }
            app.show_device = v.contains("device") && !v.contains("devices");
            app.show_about = v.contains("about");
            app.show_updates = v.contains("updates");
            if v.contains("updates-new") {
                // a pretend newer release, to see the install button
                *app.updates.state.lock().unwrap() = crate::update::State::Newer(crate::update::Release {
                    version: "1.0.0-beta.2".into(),
                    name: "RayEtch 1.0.0 Beta 2".into(),
                    notes: "Sample notes.".into(),
                    page: crate::update::RELEASES_PAGE.into(),
                    beta: true,
                    asset: Some(("RayEtch-1.0.0-beta.2-macos-universal.zip".into(), String::new())),
                    asset_size: 12_000_000,
                });
            } else if app.show_updates {
                app.updates.start(&cc.egui_ctx, false);
            }
            // RAYETCH_OPEN=shapes: the shapes menu open, with one of each new shape drawn
            if v.contains("shapes") {
                app.shape_menu_open = true;
                let star = |middle| Geometry::Star { points: STAR_POINTS, rx: 40.0, ry: 40.0, inner: STAR_INNER, middle };
                for (g, x) in [(Geometry::Polygon { sides: 3, r: 40.0, ry: Some(40.0) }, 60.0), (Geometry::Polygon { sides: 8, r: 40.0, ry: Some(40.0) }, 150.0), (star(None), 240.0), (star(Some(DUAL_STAR_MIDDLE)), 330.0)] {
                    app.doc.add_shape(Shape::new(0, g, 0, x, 200.0));
                }
            }
            // RAYETCH_OPEN=photo,preview (for testing): a 150 × 150 mm photo-like picture on an
            // Image layer at 0.1 mm, then the preview of its engraving (a job of about a million moves)
            if v.contains("photo") {
                let px = 1500u32;
                let gray: Vec<u8> = (0..px * px)
                    .map(|i| {
                        let (x, y) = ((i % px) as f64 / px as f64, (i / px) as f64 / px as f64);
                        (127.0 + 120.0 * ((x * 37.0).sin() * (y * 23.0).cos())) as u8
                    })
                    .collect();
                app.doc.layers[0].mode = CutMode::Image;
                app.doc.layers[0].interval = 0.1;
                // photo,<mode>: the layer's image mode by its saved name (dot, halftone, newsprint...)
                for m in ImageMode::ALL {
                    let name = m.label().to_lowercase().replace(' ', "");
                    if v.split(',').any(|w| w == name) {
                        app.doc.layers[0].image_mode = m;
                    }
                }
                app.doc.add_shape(Shape::new(0, Geometry::Image { w: 150.0, h: 150.0, px_w: px, px_h: px, gray }, 0, 100.0, 100.0));
                if v.contains("preview") {
                    app.open_preview();
                    // photo,preview,zoom: the preview zoomed in 8× on the middle
                    if v.contains("zoom")
                        && let Some(pv) = app.preview.as_mut()
                    {
                        pv.zoom_to(8.0);
                    }
                }
            }
            // RAYETCH_OPEN=legend: a black cut rectangle and a red filled ellipse, then the preview
            // (its legend tells the two apart)
            // RAYETCH_OPEN=portaccess (for testing): the Linux "Accesso al laser" window
            // RAYETCH_OPEN=jobtimes (for testing): a job 40 % sent, started 5 minutes ago, estimated 12
            // RAYETCH_OPEN=library (for testing): the material library tab with a sample library
            // RAYETCH_OPEN=libtab: the library tab with no library open
            if v.contains("libtab") {
                app.material_lib = Default::default();
                app.material_lib.loaded = true;
                app.right_tab = RightTab::Library;
            }
            if v.contains("library") {
                crate::material_lib::sample(&mut app);
                app.right_tab = RightTab::Library;
            }
            if v.contains("jobtimes") {
                app.job_progress = Some((400, 1000));
                let mut t = JobTimer::new(720.0, &[]);
                t.start = Instant::now() - Duration::from_secs(300);
                app.job_timer = Some(t);
            }
            if v.contains("portaccess") {
                app.port_denied = Some(if v.contains("portaccessgalvo") { "/dev/bus/usb/001/007" } else { "/dev/ttyUSB0" }.into());
            }
            // RAYETCH_OPEN=focustest / centerfinder / centerdone / machinecfg (for testing):
            // the Strumenti laser windows, the last two with sample answers from a laser
            if v.contains("focustest") {
                app.open_focus_test();
            }
            if v.contains("centerfinder") {
                app.open_center_finder();
            }
            if v.contains("centerdone") {
                let pts = vec![[120.0, 180.0], [80.0, 120.0], [160.0, 110.0]];
                let center = crate::machine_tools::circle_center(pts[0], pts[1], pts[2]);
                app.center_finder = Some(crate::machine_tools::CenterFinder { pts, center, add_circle: true, error: false });
            }
            // RAYETCH_OPEN=movetab: the Sposta panel; optimizewin: Ottimizza forme on a traced-like
            // circle of 360 points, arcs at 0.04 mm
            // RAYETCH_OPEN=maskflat: a picture masked by a circle, then "Ritaglia immagine con la
            // maschera", left selected
            if v.contains("maskflat") {
                let px = 400u32;
                let gray: Vec<u8> = (0..px * px).map(|i| (((i % px) / 20 + (i / px) / 20) % 2 * 120 + 40) as u8).collect();
                let img = app.doc.add_shape(Shape::new(0, Geometry::Image { w: 120.0, h: 120.0, px_w: px, px_h: px, gray }, 0, 150.0, 200.0));
                let c = app.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: 40.0, ry: 40.0 }, 1, 150.0, 200.0));
                app.selection = vec![img, c];
                app.apply_mask();
                app.flatten_mask();
            }
            // RAYETCH_OPEN=devwizard: Periferiche with Crea manualmente at its origin step
            if v.contains("devwizard") {
                app.open_devices();
                if let Some(st) = app.devices_ui.as_mut() {
                    let mut d = Device::default();
                    d.name = "Il mio laser".into();
                    st.wizard = Some(crate::devices::NewDeviceWizard { step: 3, d });
                }
            }
            // RAYETCH_OPEN=devgalvo: Impostazioni periferica on its first tab for a galvo laser
            if v.contains("devgalvo") {
                app.doc.device.controller = crate::devicetypes::GALVO.into();
                crate::devicetypes::apply_type_defaults(&mut app.doc.device);
                app.show_device = true;
                app.device_tab = 1;
            }
            // RAYETCH_OPEN=textcircle: a text applied to a 60 mm circle
            if v.contains("textcircle") {
                let c = app.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: 60.0, ry: 60.0 }, 0, 200.0, 200.0));
                app.new_text = "RayEtch su un cerchio".into();
                app.text_size = 14.0;
                let t = app.make_text_shape([200.0, 200.0]);
                app.selection = vec![t, c];
                app.text_on_path();
            }
            if v.contains("movetab") {
                app.right_tab = RightTab::Move;
            }
            // the camera, file list and macro panels (a camera that is set up but never opened,
            // a made-up overlay, made-up marks and macros)
            if v.contains("camtab") || v.contains("pnctab") {
                use crate::camera::*;
                app.prefs.shown.cameras = true;
                app.right_tab = RightTab::Cameras;
                app.camera.device = Some(app.doc.device.name.clone());
                let (w, h) = (app.doc.device.width, app.doc.device.height);
                let al = Alignment { img: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], bed: vec![[0.0, h], [w, h], [w, 0.0], [0.0, 0.0]], frame: [640, 480], ..Default::default() };
                app.camera.confs = vec![CameraConf { id: 1, name: "USB Camera".into(), alignment: Some(al), lens: Some(Lens::default()), ..Default::default() }];
                app.camera.overlay_on = [true, true];
                app.camera.opacity = [0.6, 1.0];
                let mut o = Overlay::new(w, h, 600);
                for y in 0..o.h {
                    for x in 0..o.w {
                        let i = (y * o.w + x) * 4;
                        let v = (150 + ((x / 40 + y / 40) % 2) * 60) as u8;
                        o.rgba[i..i + 4].copy_from_slice(&[v, v.saturating_sub(20), v.saturating_sub(50), 255]);
                    }
                }
                app.camera.overlays[0] = Some(o);
                app.camera.usb = Some(std::sync::Arc::new(std::sync::Mutex::new(Some(vec!["USB Camera".into()]))));
                if v.contains("camadd") {
                    app.camera.ui.add = Some(crate::camera_ui::AddWin { step: 0, network: false, conf: CameraConf { name: "Telecamera 2".into(), ..Default::default() }, url: "http://".into() });
                }
                if v.contains("camedit") {
                    app.camera.ui.edit = Some(1);
                }
            }
            if v.contains("pnctab") {
                app.prefs.shown.camera_pnc = true;
                app.right_tab = RightTab::CameraPnc;
                let l = 5;
                for c in [[30.0, 30.0], [270.0, 30.0], [270.0, 200.0], [30.0, 200.0]] {
                    let ring = (0..48).map(|k| {
                        let t = k as f64 / 48.0 * std::f64::consts::TAU;
                        [c[0] + 2.5 * t.cos(), c[1] + 2.5 * t.sin()]
                    });
                    app.doc.add_shape(Shape::new(0, Geometry::Path { subpaths: vec![Polyline { pts: ring.collect(), closed: true }] }, l, 0.0, 0.0));
                }
            }
            if v.contains("filestab") {
                app.prefs.shown.files = true;
                app.right_tab = RightTab::Files;
            }
            if v.contains("macrotab") {
                app.prefs.shown.macros = true;
                app.right_tab = RightTab::Macros;
                app.macros.list = Some(vec![
                    crate::macros::Macro { label: "Aria ON".into(), content: "M8".into(), shortcut: "F2".into() },
                    crate::macros::Macro { label: "Aria OFF".into(), content: "M9".into(), shortcut: String::new() },
                    crate::macros::Macro { label: "Parcheggio".into(), content: "G0 X0 Y300".into(), shortcut: String::new() },
                    crate::macros::Macro { label: "Puntatore".into(), content: "M3 S10".into(), shortcut: String::new() },
                ]);
                if v.contains("macroedit") {
                    let m = app.macros.list().get(0).cloned().unwrap_or_default();
                    app.macros.edit = Some(crate::macros::Edit { index: Some(0), m, recording: false });
                }
            }
            // the hotkey editor, the bundle and backup windows, beginner mode (for testing)
            if v.contains("hotkeyed") {
                app.show_shortcuts = true;
            }
            if v.contains("bundleexp") {
                app.export_bundle();
            }
            if v.contains("prefsbackups") {
                app.open_prefs_backups();
            }
            if v.contains("beginner") {
                app.prefs.beginner_mode = true;
                crate::prefs::set_current(&app.prefs);
            }
            if v.contains("optimizewin") {
                let pts: Vec<P2> = (0..360).map(|k| {
                    let a = (k as f64).to_radians();
                    [40.0 * a.cos() + 0.05 * (a * 37.0).sin(), 40.0 * a.sin()]
                }).collect();
                let id = app.doc.add_shape(Shape::new(0, Geometry::Path { subpaths: vec![Polyline { pts, closed: true }] }, 0, 150.0, 250.0));
                app.selection = vec![id];
                app.open_optimize();
                if let Some(crate::editops::EditDialog::Optimize(o)) = app.edit_dialog.as_mut() {
                    o.arc = 20;
                }
            }
            if v.contains("machinecfg") {
                let mut m = crate::machine_tools::MachineSettings::default();
                for (n, val) in [(0, "10"), (1, "25"), (10, "1"), (11, "0.010"), (12, "0.002"), (13, "0"), (20, "0"), (21, "0"), (22, "1"), (30, "1000"), (31, "0"), (32, "1"), (100, "80.000"), (101, "80.000"), (110, "6000.000"), (111, "6000.000"), (120, "1000.000"), (121, "1000.000"), (130, "400.000"), (131, "400.000")] {
                    m.values.insert(n, val.into());
                }
                m.edits.insert(110, "8000.000".into());
                m.note = "20 impostazioni lette dal laser".into();
                app.machine_settings = Some(m);
            }
            if v.contains("legend") {
                app.doc.add_shape(Shape::new(0, Geometry::Rect { w: 70.0, h: 140.0, radius: 0.0 }, 0, 120.0, 200.0));
                app.doc.layers[2].mode = CutMode::Fill;
                app.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: 15.0, ry: 22.0 }, 2, 120.0, 210.0));
                // legend,text: filled text on a blue Fill layer too
                if v.contains("text") {
                    app.doc.layers[1].mode = CutMode::Fill;
                    app.new_text = "RayEtch".into();
                    app.text_size = 20.0;
                    app.current_layer = 1;
                    app.make_text_shape([120.0, 150.0]);
                }
                app.open_preview();
            }
            // RAYETCH_OPEN=rotate: one rectangle picked and turned 20°, to show the rotate arrows
            // (run with RAYETCH_SHIFT=1 so Shift counts as held)
            if v.contains("rotate") {
                let a = app.doc.add_shape(Shape::new(0, Geometry::Rect { w: 120.0, h: 70.0, radius: 0.0 }, 0, 200.0, 220.0));
                app.selection = vec![a];
                app.rotate_sel(20.0);
            }
            // RAYETCH_OPEN=circles: circles of 5, 7 and 12 mm, the Seleziona cerchi window open
            if v.contains("circles") {
                for (i, d) in [5.0, 7.0, 12.0].into_iter().enumerate() {
                    app.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: d / 2.0, ry: d / 2.0 }, 0, 150.0 + 30.0 * i as f64, 200.0));
                }
                app.edit_dialog = Some(crate::editops::EditDialog::Circles { range: false, diameter: 5.0, max: 10.0 });
            }
            // RAYETCH_OPEN=slots: three 3 mm slots and a 5 mm one picked, Ridimensiona le fessure open
            if v.contains("slots") {
                let mut ids = Vec::new();
                for (i, (w, h)) in [(3.0, 30.0), (3.0, 20.0), (40.0, 3.0), (5.0, 30.0)].into_iter().enumerate() {
                    ids.push(app.doc.add_shape(Shape::new(0, Geometry::Rect { w, h, radius: 0.0 }, 0, 150.0 + 30.0 * i as f64, 200.0)));
                }
                // and a panel with two 3 mm notches and two 3 mm tabs on its top edge
                let mut pts = vec![[120.0, 120.0], [240.0, 120.0], [240.0, 160.0]];
                for (x, notch) in [(220.0, true), (190.0, false), (160.0, true), (140.0, false)] {
                    let y = if notch { 157.0 } else { 163.0 };
                    pts.extend([[x, 160.0], [x, y], [x - 10.0, y], [x - 10.0, 160.0]]);
                }
                pts.push([120.0, 160.0]);
                ids.push(app.doc.add_shape(Shape::new(0, Geometry::Path { subpaths: vec![crate::model::Polyline { pts, closed: true }] }, 0, 0.0, 0.0)));
                app.selection = ids;
                let mut d = crate::toolsmenu::SlotDialog::default();
                // slots,tab / slots,depth: that choice made in the window
                if v.contains("tab") {
                    d.adjust = crate::toolsmenu::SlotAdjust::TabHeight;
                } else if v.contains("depth") {
                    d.adjust = crate::toolsmenu::SlotAdjust::Depth;
                }
                // slots,miss: an old thickness that matches nothing (the reason shows)
                if v.contains("miss") {
                    d.old = 5.0;
                }
                // slots,unsup: only an ellipse and an open line selected (the reasons show)
                if v.contains("unsup") {
                    let e = app.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: 15.0, ry: 10.0 }, 0, 300.0, 250.0));
                    let l = app.doc.add_shape(Shape::new(0, Geometry::Path { subpaths: vec![crate::model::Polyline { pts: vec![[280.0, 300.0], [330.0, 310.0]], closed: false }] }, 0, 0.0, 0.0));
                    app.selection = vec![e, l];
                }
                app.slot_dialog = Some(d);
            }
            // RAYETCH_OPEN=warp4 / warp16: a 100 mm square picked, the 4- or 16-point warp started
            if v.contains("warp4") || v.contains("warp16") {
                let a = app.doc.add_shape(Shape::new(0, Geometry::Rect { w: 100.0, h: 100.0, radius: 0.0 }, 0, 200.0, 200.0));
                app.selection = vec![a];
                app.start_warp(if v.contains("warp16") { 4 } else { 2 });
            }
            // RAYETCH_OPEN=art: the Libreria artistica panel with three drawings kept from the
            // project (a test run saves no library)
            if v.contains("art") {
                let shapes = [
                    Geometry::Rect { w: 80.0, h: 50.0, radius: 8.0 },
                    Geometry::Ellipse { rx: 40.0, ry: 40.0 },
                    Geometry::Polygon { sides: 6, r: 40.0, ry: None },
                ];
                for (i, g) in shapes.into_iter().enumerate() {
                    let a = app.doc.add_shape(Shape::new(0, g, i, 120.0 + 100.0 * i as f64, 250.0));
                    app.selection = vec![a];
                    crate::artlib::add_selection(&mut app);
                }
                app.selection.clear();
            }
            // RAYETCH_OPEN=combine: two overlapping squares picked, the combine menu open
            // (and with "assist" the assistant showing the union)
            if v.contains("combine") {
                let a = app.doc.add_shape(Shape::new(0, Geometry::Rect { w: 80.0, h: 80.0, radius: 0.0 }, 0, 160.0, 220.0));
                let b = app.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: 45.0, ry: 45.0 }, 0, 215.0, 175.0));
                app.selection = vec![a, b];
                app.combine_menu_open = !v.contains("assist");
                if v.contains("assist") {
                    app.open_combine_assistant();
                    if let Some(c) = app.combine_assist.as_mut() {
                        c.applied = Some(crate::combine::CombineOp::Subtract);
                    }
                }
            }
            if v.contains("devices") {
                app.open_devices();
                if v.contains("manual") {
                    if let Some(st) = app.devices_ui.as_mut() {
                        let mut d = Device::default();
                        d.name = tr("Il mio laser").into();
                        st.editor = Some((None, d));
                    }
                }
            }
            if v.contains("editor") {
                app.editor_layer = Some(0);
                app.editor_tab = if v.contains("advanced") { 1 } else { 0 };
                if v.contains("offsetfill") {
                    app.doc.layers[0].mode = CutMode::OffsetFill;
                } else if v.contains("image") {
                    let cs = &mut app.doc.layers[0];
                    cs.mode = CutMode::Image;
                    cs.image_mode = ImageMode::Stucki;
                    cs.speed = DEFAULT_SPEED_MM_MIN;
                    cs.max_power = 20.0;
                    cs.min_power = 20.0;
                    cs.interval = 0.1;
                    cs.angle = 0.0;
                    cs.bidir = true;
                    cs.negative = false;
                    cs.output = true;
                    cs.air = true;
                    cs.passes = 1;
                    cs.ramp_length = 0.0;
                    cs.dot_width_on = false;
                    cs.dot_width = 0.08;
                    cs.pass_through = false;
                    cs.cells_per_inch = 50.0;
                    cs.halftone_angle = 22.5;
                    cs.fill_grouping = FillGrouping::MergeAll;
                } else if v.contains("fill") {
                    app.doc.layers[0].mode = CutMode::Fill;
                }
            }
        }
        app
    }

    fn create(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>) -> Self {
        // theme: the saved choice (themes/theme.ini in the settings folder), dark by default;
        // RAYETCH_THEME=light|dark (for testing) overrides it for this run only
        let light = std::env::var("RAYETCH_THEME").ok().map(|t| t == "light").unwrap_or_else(crate::theme::saved_light);
        crate::theme::set_light(&cc.egui_ctx, light);
        crate::theme::use_system_fonts(&cc.egui_ctx);
        crate::theme::STEADY_NO_SAVE.store(screenshot.is_some(), std::sync::atomic::Ordering::Relaxed);
        // language: the saved choice, otherwise the system's
        crate::i18n::set(crate::i18n::load_choice().unwrap_or_else(crate::i18n::system_lang));
        // RAYETCH_LANG=de (for testing) overrides it for this run only
        if let Some(l) = std::env::var("RAYETCH_LANG").ok().and_then(|c| crate::i18n::Lang::from_code(&c)) {
            crate::i18n::set(l);
        }
        let ports = crate::laser::list_ports();
        RayEtch {
            doc: Document::default(),
            path: None,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            last_checkpoint_frame: 0,
            selection: Vec::new(),
            tool: Tool::Select,
            view: View { zoom: 2.0, offset: egui::vec2(40.0, 840.0), fit_pending: true, auto_fit: true, last_area: egui::Vec2::ZERO },
            drag: Drag::None,
            line_pts: Vec::new(),
            cursor_world: None,
            clipboard: Vec::new(),
            clip_out: None,
            window_focused: true,
            screen_checked: false,
            edit_switches: [true; 3],
            checklist: None,
            device_tab: 0,
            scan_row: None,
            checklist_text: None,
            port_denied: None,
            port_access_later: Vec::new(),
            port_access_job: None,
            text_edit: None,
            barcode_dialog: None,
            edit_dialog: None,
            flash: None,
            show_undo_history: false,
            show_notes: false,
            show_shortcuts: false,
            menu_dirty: false,
            node_edit: Default::default(),
            warp: None,
            tangent: Default::default(),
            slot_dialog: None,
            slot_hover: None,
            canvas_rect: None,
            slot_last: Default::default(),
            two_point: Default::default(),
            arrange_dialog: None,
            nest_dialog: None,
            nest_job: None,
            export_choice: None,
            move_menu_open: false,
            pnc: Default::default(),
            rotary_dialog: None,
            taper_dialog: None,
            camera: Default::default(),
            macros: Default::default(),
            bundles: Default::default(),
            files: Default::default(),
            focus_test: None,
            center_finder: None,
            machine_settings: None,
            web_tools_edit: None,
            web_notice: None,
            repaint_ctx: None,
            current_layer: 0,
            selected_row: None,
            trace_request: None,
            art: Default::default(),
            row_follows: Vec::new(),
            right_tab: RightTab::Laser,
            reset_layout: false,
            start_shift_checked: false,
            right_width: crate::i18n::load_json::<f32>("panel_width.json").filter(|w| w.is_finite()).unwrap_or(crate::panels::RIGHT_WIDTH_DEFAULT).clamp(crate::panels::RIGHT_WIDTH_MIN, crate::panels::RIGHT_WIDTH_MAX),
            job_opts: JobOptions { start_from: StartFrom::AbsoluteCoords, job_origin: 6, selected_only: false, optimize: true, selection_origin: false },
            laser: Laser::new(cc.egui_ctx.clone()),
            connected: None,
            port_sel: String::new(),
            autocon: AutoConnect::default(),
            ports,
            machine_state: tr("Scollegato").into(),
            head_pos: None,
            job_progress: None,
            job_timer: None,
            paused: false,
            console: vec![tr("RayEtch 1.0 — software laser libero, licenza open source Apache 2.0. Nessuna attivazione richiesta.").into()],
            console_input: String::new(),
            jog_dist: 10.0,
            jog_speed: 3000.0,
            head_z: None,
            job_view: None,
            jog_z_dist: 10.0,
            jog_z_speed: 600.0,
            goto_pos: [0.0, 0.0],
            saved_positions: crate::movepanel::load_positions(),
            saved_pos_sel: None,
            positions_window: None,
            preview: None,
            show_device: false,
            show_about: false,
            bug_report: None,
            show_updates: false,
            updates: Default::default(),
            auto_update_pending: false,
            relaunch_on_exit: None,
            import_job: None,
            show_settings: false,
            prefs: crate::prefs::Prefs::default(),
            prefs_draft: None,
            prefs_updates: None,
            settings_tab: 0,
            last_autosave: 0.0,
            measure: Default::default(),
            device_draft: None,
            editor_layer: None,
            test_edit: None,
            material_lib: Default::default(),
            lib_edit: None,
            editor_orig: None,
            editor_tab: 0,
            cut_defaults: crate::i18n::load_cut_defaults(),
            textures: HashMap::new(),
            texture_keys: HashMap::new(),
            anchor: 4,
            lock_ratio: false,
            rot_input: 0.0,
            rot_for: Vec::new(),
            focus_text_box: false,
            text_caret: None,
            focus_text_at: None,
            text_style: Default::default(),
            fillet_radius: crate::shapetools::DEFAULT_RADIUS,
            tools_rect: None,
            page_rename: None,
            scale_pct: [100.0, 100.0],
            status: tr("Pronto").into(),
            screenshot: screenshot.map(|path| ScreenshotState { path, frames: 0, requested: false, image: Arc::new(Mutex::new(None)) }),
            new_text: "RayEtch".into(),
            text_size: 20.0,
            text_font: crate::text::fonts()[0].name.clone(),
            polygon_sides: 6,
            shape_tool: Tool::Rect,
            tab_drag: None,
            shape_menu_open: false,
            combine_menu_open: false,
            combine_assist: None,
            combine_current: Some(crate::combine::CombineOp::Union),
            menu_hold_opened: false,
            input_script: scripted_input(),
            input_frame: 0,
            title_cache: String::new(),
            // RAYETCH_WINDOW_MENU=1 (for testing): the window's own menu bar, as on Windows and Linux
            system_menu: if std::env::var_os("RAYETCH_WINDOW_MENU").is_some() { None } else { crate::sysmenu::install(&cc.egui_ctx) },
            confirm: None,
            allow_close: false,
            offset_settings: Default::default(),
            offset_open: false,
            offset_preview: Vec::new(),
            offset_overlap: false,
            interval_test: None,
            material_test: None,
            material_presets: crate::i18n::load_json("material_test_presets.json").unwrap_or_default(),
            material_preset_sel: String::new(),
            device_list: crate::devices::DeviceList::load(),
            device_sel: None,
            devices_ui: None,
            no_device_warning: false,
            device_job: None,
            frame_loop: None,
            start_warning: None,
            live_frame: None,
        }
    }

    // ---------- undo ----------

    /// Save the document for undo. Changes on consecutive frames (a drag) share one step.
    pub fn checkpoint(&mut self, frame: u64) {
        if frame > self.last_checkpoint_frame + 1 || frame == 0 {
            self.undo.push(self.doc.clone());
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.last_checkpoint_frame = frame;
        self.dirty = true;
    }

    pub fn checkpoint_now(&mut self) {
        self.undo.push(self.doc.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        self.last_checkpoint_frame = 0;
    }

    pub fn do_undo(&mut self) {
        if let Some(d) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.doc, d));
            self.clean_selection();
            self.status = tr("Annullato").into();
        }
    }

    pub fn do_redo(&mut self) {
        if let Some(d) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.doc, d));
            self.clean_selection();
            self.status = tr("Ripetuto").into();
        }
    }

    fn clean_selection(&mut self) {
        let ids: Vec<u64> = self.doc.shapes.iter().map(|s| s.id).collect();
        self.selection.retain(|id| ids.contains(id));
    }

    // ---------- files ----------

    /// CloseProject 0x100c4b2cc asks only when the project is modified and holds a shape.
    pub fn needs_save_prompt(&self) -> bool {
        self.dirty && !self.doc.shapes.is_empty() && self.screenshot.is_none()
    }

    /// Run `action` now, or first ask whether to save the modified project.
    pub fn request_close(&mut self, action: PendingClose, ctx: &egui::Context) {
        if self.needs_save_prompt() {
            self.confirm = Some(action);
        } else {
            self.finish_close(action, ctx);
        }
    }

    fn finish_close(&mut self, action: PendingClose, ctx: &egui::Context) {
        match action {
            PendingClose::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            PendingClose::New => self.new_doc_now(),
            PendingClose::Open(Some(p)) => self.open_path_now(p),
            PendingClose::Open(None) => self.open_dialog_now(),
        }
    }

    /// The question itself: Salva, Non salvare (Discard) or Annulla, as in the original.
    pub fn save_prompt(&mut self, ctx: &egui::Context) {
        // closing the window (red button, ⌘Q, Esci) goes through the same question
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            if self.needs_save_prompt() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.confirm.is_none() {
                    self.confirm = Some(PendingClose::Quit);
                }
            }
        }
        let Some(action) = self.confirm.clone() else { return };
        enum Choice {
            Save,
            Discard,
            Cancel,
        }
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::unique("save_prompt")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading(tr("Salvare il progetto?"));
            ui.add_space(6.0);
            ui.label(tr("Il progetto è stato modificato.\n\nVuoi salvarlo prima di chiuderlo?"));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(egui::RichText::new(tr("Salva")).strong()).min_size(egui::vec2(96.0, 26.0))).clicked() {
                    choice = Some(Choice::Save);
                }
                if ui.add(egui::Button::new(tr("Non salvare")).min_size(egui::vec2(96.0, 26.0))).clicked() {
                    choice = Some(Choice::Discard);
                }
                if ui.add(egui::Button::new(crate::i18n::cancel()).min_size(egui::vec2(96.0, 26.0))).clicked() {
                    choice = Some(Choice::Cancel);
                }
            });
        });
        if choice.is_none() && (modal.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            choice = Some(Choice::Cancel);
        }
        match choice {
            Some(Choice::Save) => {
                self.confirm = None;
                self.save(false);
                // a cancelled or failed save keeps the project open (SaveProject returns false)
                if !self.dirty {
                    self.finish_close(action, ctx);
                }
            }
            Some(Choice::Discard) => {
                self.confirm = None;
                self.finish_close(action, ctx);
            }
            Some(Choice::Cancel) => self.confirm = None,
            None => {}
        }
    }

    pub fn new_doc(&mut self, ctx: &egui::Context) {
        self.request_close(PendingClose::New, ctx);
    }

    fn new_doc_now(&mut self) {
        let device = self.doc.device.clone();
        self.checkpoint_now();
        self.doc = Document::default();
        self.doc.device = device;
        self.apply_layer_defaults();
        self.apply_job_defaults();
        self.path = None;
        self.dirty = false;
        self.selection.clear();
        self.view.fit_pending = true;
        self.status = tr("Nuovo progetto").into();
    }

    pub fn open_dialog(&mut self, ctx: &egui::Context) {
        self.request_close(PendingClose::Open(None), ctx);
    }

    pub fn open_path(&mut self, p: PathBuf, ctx: &egui::Context) {
        self.request_close(PendingClose::Open(Some(p)), ctx);
    }

    fn open_dialog_now(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter(tr("Progetto RayEtch"), &["rayetch", "beamforge", "json", crate::filemenu::TEMPLATE_EXT])
            .add_filter(tr("Progetto LightBurn"), &["lbrn2", "lbrn"])
            .pick_file()
        {
            self.open_path_now(p);
        }
    }

    pub fn open_path_now(&mut self, p: PathBuf) {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext == "lbrn" || ext == "lbrn2" {
            self.open_lightburn(p);
            return;
        }
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Document>(&s).map_err(|e| e.to_string())) {
            Ok(mut d) => {
                while d.layers.len() < LAYER_COUNT {
                    let i = d.layers.len();
                    let mut c = CutSetting::default();
                    c.name = layer_name(i);
                    d.layers.push(c);
                }
                self.checkpoint_now();
                self.doc = d;
                self.restore_job_state();
                // a template opens as a new project without a name ("Modelli recenti")
                let template = p.extension().is_some_and(|e| e == crate::filemenu::TEMPLATE_EXT);
                self.path = if template { None } else { Some(p.clone()) };
                if self.screenshot.is_none() {
                    crate::filemenu::push_recent(&p);
                    self.menu_dirty = true;
                }
                self.show_notes = self.doc.show_notes_on_open && !self.doc.notes.trim().is_empty();
                self.dirty = false;
                self.selection.clear();
                self.textures.clear();
                self.view.fit_pending = true;
                self.status = trf("Aperto {}", &[&p.display()]);
            }
            Err(e) => self.status = trf("Impossibile aprire il progetto: {}", &[&e]),
        }
    }

    /// A LightBurn project (.lbrn, .lbrn2) opened as a new project without a name: its shapes where
    /// they were, its groups, and its layers' settings (name, mode, speed, power, passes, interval,
    /// angle). Saving asks for a RayEtch file, so the LightBurn file is never overwritten.
    pub fn open_lightburn(&mut self, p: PathBuf) {
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => {
                self.status = trf("Impossibile aprire il progetto: {}", &[&e]);
                return;
            }
        };
        let shapes = match crate::formats::project::lightburn(&bytes) {
            Ok(s) => s,
            Err(e) => {
                self.status = trf("Impossibile aprire il progetto: {}", &[&e]);
                return;
            }
        };
        self.checkpoint_now();
        let mut d = Document::default();
        d.device = self.doc.device.clone();
        while d.layers.len() < LAYER_COUNT {
            let i = d.layers.len();
            let mut c = CutSetting::default();
            c.name = layer_name(i);
            d.layers.push(c);
        }
        // the file's group numbers become ids of this document
        let mut map: std::collections::HashMap<u64, u64> = std::collections::HashMap::new();
        for mut s in shapes {
            s.groups = s.groups.iter().map(|g| *map.entry(*g).or_insert_with(|| d.alloc_id())).collect();
            d.add_shape(s);
        }
        // the layers' settings, each on its row (pictures or lines) now that the shapes are in
        for c in crate::formats::project::lightburn_cuts(&bytes) {
            crate::formats::project::apply_lightburn_cut(&mut d, &c);
        }
        self.doc = d;
        self.path = None;
        self.dirty = true;
        self.selection.clear();
        self.textures.clear();
        self.view.fit_pending = true;
        if self.screenshot.is_none() {
            crate::filemenu::push_recent(&p);
            self.menu_dirty = true;
        }
        self.status = trf("Aperto progetto LightBurn {} ({} forme)", &[&p.display(), &self.doc.shapes.len()]);
    }

    pub fn save(&mut self, save_as: bool) {
        let path = if save_as || self.path.is_none() {
            rfd::FileDialog::new().add_filter(tr("Progetto RayEtch"), &["rayetch"]).set_file_name("design.rayetch").save_file()
        } else {
            self.path.clone()
        };
        let Some(p) = path else { return };
        self.store_job_state();
        match serde_json::to_string(&self.doc).map_err(|e| e.to_string()).and_then(|s| crate::fileicon::safe_write(&p, s.as_bytes())) {
            Ok(()) => {
                crate::fileicon::mark_saved(&p);
                crate::filemenu::push_recent(&p);
                self.menu_dirty = true;
                self.path = Some(p.clone());
                self.dirty = false;
                // MainWindow::SaveProject 0x10098548c: "Project file saved as %1."
                self.status = trf("File di progetto salvato come {}.", &[&p.display()]);
            }
            Err(e) => self.status = trf("Salvataggio non riuscito: {}", &[&e]),
        }
    }

    pub fn import_dialog(&mut self) {
        use crate::formats::{IMAGE_EXTS, MODEL_EXTS, PCB_EXTS, VECTOR_EXTS, all_exts};
        // the same groups as the original's Import dialog
        let all = all_exts();
        if let Some(p) = rfd::FileDialog::new()
            .add_filter(tr("Tutti supportati"), &all)
            .add_filter(tr("File di immagine"), IMAGE_EXTS)
            .add_filter(tr("File vettoriali"), VECTOR_EXTS)
            .add_filter(tr("File di oggetti 3D"), MODEL_EXTS)
            .add_filter(tr("File PCB"), PCB_EXTS)
            .pick_file()
        {
            self.import_path(&p);
        }
    }

    /// Where an imported drawing's middle goes: the middle of what the canvas shows, or the middle
    /// of the work area before the canvas has been drawn once.
    fn import_point(&self) -> P2 {
        let a = self.view.last_area;
        // "Centra le forme importate nella finestra Modifica": the middle of what is on screen;
        // off (the original's default), the middle of the work area
        if self.prefs.center_imported && a.x > 1.0 && a.y > 1.0 && self.view.zoom > 0.0 {
            let z = self.view.zoom;
            [((a.x / 2.0 - self.view.offset.x) / z) as f64, ((self.view.offset.y - a.y / 2.0) / z) as f64]
        } else {
            [self.doc.device.width / 2.0, self.doc.device.height / 2.0]
        }
    }

    /// Import a file without freezing the window: the file is read and turned into shapes on a
    /// background thread (`poll_import` adds them when done). A file iCloud keeps only in the cloud
    /// ("dataless") makes the first read wait for its download, which can take minutes or never end
    /// offline; the window stays usable meanwhile and the import can be cancelled.
    /// --screenshot runs import at once, so their test setups see the shapes straight away.
    pub fn import_path(&mut self, p: &std::path::Path) {
        // RAYETCH_ASYNC_IMPORT=1 (for testing): a --screenshot run imports in the background too,
        // to see the "Importing…" window
        if self.screenshot.is_some() && std::env::var_os("RAYETCH_ASYNC_IMPORT").is_none() {
            let r = crate::formats::import_file(p);
            self.finish_import(p, r);
            return;
        }
        let icloud = crate::import_job::in_cloud_only(p);
        if icloud {
            crate::import_job::request_download(p);
        }
        self.import_job = Some(crate::import_job::ImportJob::start(p.to_path_buf(), icloud));
    }

    /// Show the import in progress and add its shapes once the background read is done.
    pub fn poll_import(&mut self, ctx: &egui::Context) {
        let Some(job) = self.import_job.as_ref() else { return };
        if let Some(result) = job.take_result() {
            let path = job.path.clone();
            self.import_job = None;
            self.finish_import(&path, result);
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        if crate::import_job::window(ctx, job) {
            // cancelled: the background read is left to end on its own and its result dropped
            self.status = trf("Importazione annullata: {}", &[&job.path.display()]);
            self.import_job = None;
        }
    }

    fn finish_import(&mut self, p: &std::path::Path, result: Result<crate::formats::Imported, String>) {
        use crate::formats::Imported;
        let imported = match result {
            Ok(i) => i,
            Err(e) => {
                // the original shows a message box (Core_Message::ShowError in ImportFileShapes
                // 0x100982974); a line in the status bar alone looked like nothing happened
                if self.screenshot.is_none() {
                    rfd::MessageDialog::new()
                        .set_level(rfd::MessageLevel::Error)
                        .set_title(tr("Importazione non riuscita"))
                        .set_description(format!("{}\n\n{}", p.display(), e))
                        .show();
                }
                self.status = e;
                return;
            }
        };
        match imported {
            Imported::Placed(shapes) => {
                // a project's shapes keep their place; its groups get new ids here
                self.checkpoint_now();
                // a LightBurn project's layer settings go to the layers this document doesn't use yet
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                let used_before = self.doc.used_layers();
                let mut map: std::collections::HashMap<u64, u64> = std::collections::HashMap::new();
                let outer = (self.prefs.group_imported && shapes.len() > 1).then(|| self.doc.alloc_id());
                let mut ids = Vec::new();
                for mut s in shapes {
                    let mut gs: Vec<u64> = outer.into_iter().collect();
                    for g in &s.groups {
                        let id = *map.entry(*g).or_insert_with(|| self.doc.alloc_id());
                        gs.push(id);
                    }
                    s.groups = gs;
                    ids.push(self.doc.add_shape(s));
                }
                if (ext == "lbrn" || ext == "lbrn2")
                    && let Ok(bytes) = std::fs::read(&p)
                {
                    for c in crate::formats::project::lightburn_cuts(&bytes) {
                        if !used_before.contains(&c.index) {
                            crate::formats::project::apply_lightburn_cut(&mut self.doc, &c);
                        }
                    }
                }
                // "Seleziona le forme importate"
                self.selection = if self.prefs.select_imported { ids } else { Vec::new() };
                self.status = trf("Importato {}", &[&p.display()]);
            }
            Imported::Shapes(mut shapes) => {
                self.checkpoint_now();
                // MainWindow::ImportFile (0x100980068) hands ImportFileShapes the work area's point with
                // ALIGN_H/ALIGN_V = centre: the drawing's middle goes there instead of staying at the file's
                // own coordinates (a DXF drawn far from 0,0 used to land off the page and seem not
                // imported). PCB files keep theirs (TranslatorDescriptor::UsesAbsoluteCoordinates), so
                // the layers of one board stay lined up.
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                if !crate::formats::PCB_EXTS.contains(&ext.as_str()) {
                    let mut b = BBox::empty();
                    for s in &shapes {
                        let sb = s.bbox();
                        if sb.is_valid() {
                            b.add(sb.min);
                            b.add(sb.max);
                        }
                    }
                    if b.is_valid() {
                        let (c, target) = (b.center(), self.import_point());
                        for s in &mut shapes {
                            s.tx += target[0] - c[0];
                            s.ty += target[1] - c[1];
                        }
                    }
                }
                // "Raggruppa le forme importate": the file comes in as one group of its pieces
                let gid = (self.prefs.group_imported && shapes.len() > 1).then(|| self.doc.alloc_id());
                let mut ids = Vec::new();
                for mut s in shapes {
                    if let Some(g) = gid {
                        s.groups = vec![g];
                    }
                    ids.push(self.doc.add_shape(s));
                }
                // "Seleziona le forme importate"
                self.selection = if self.prefs.select_imported { ids } else { Vec::new() };
                self.status = trf("Importato {}", &[&p.display()]);
            }
            Imported::Image(mut s) => {
                self.checkpoint_now();
                // put images (pictures and 3D depth maps) on a free layer set to Image mode
                let used = self.doc.used_layers();
                let layer = (0..CUT_LAYER_COUNT).find(|l| !used.contains(l)).unwrap_or(0);
                if self.doc.layers[layer].mode != CutMode::Image {
                    let cs = &mut self.doc.layers[layer];
                    cs.mode = CutMode::Image;
                    cs.speed = DEFAULT_SPEED_MM_MIN;
                    cs.max_power = 20.0;
                    cs.interval = 0.1;
                }
                s.layer = layer;
                let id = self.doc.add_shape(s);
                self.selection = vec![id];
                self.status = trf("Importato {}", &[&p.display()]);
            }
        }
    }

    pub fn export_svg(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).set_file_name("design.svg").save_file() else { return };
        match std::fs::write(&p, self.svg_text()) {
            Ok(()) => self.status = trf("Esportato {}", &[&p.display()]),
            Err(e) => self.status = trf("Impossibile esportare: {}", &[&e]),
        }
    }

    /// The drawing as SVG (mm, Y down), each layer in its colour.
    pub fn svg_text(&self) -> String {
        let w = self.doc.device.width;
        let h = self.doc.device.height;
        let mut s = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n"
        );
        for sh in &self.doc.shapes {
            if matches!(sh.geom, Geometry::Image { .. }) {
                continue;
            }
            let c = PALETTE[sh.layer];
            let mut d = String::new();
            for pl in sh.world_paths() {
                for (i, p) in pl.pts.iter().enumerate() {
                    d.push_str(&format!("{}{:.3},{:.3} ", if i == 0 { "M" } else { "L" }, p[0], h - p[1]));
                }
                if pl.closed {
                    d.push_str("Z ");
                }
            }
            s.push_str(&format!(
                "  <path d=\"{}\" fill=\"none\" stroke=\"#{:02x}{:02x}{:02x}\" stroke-width=\"0.1\"/>\n",
                d.trim(),
                c[0],
                c[1],
                c[2]
            ));
        }
        s.push_str("</svg>\n");
        s
    }

    // ---------- job ----------

    /// The job as the laser gets it: Stampa e taglia and the rotary applied (lasertools.rs).
    pub fn plan_job(&self) -> Job {
        let opts = self.output_opts();
        let mut job = gcode::plan(&self.doc, &self.selection, &opts);
        self.output_transform(&mut job);
        job
    }

    pub fn job_gcode(&self) -> (Job, String) {
        let job = self.plan_job();
        let g = self.rotary_axis_text(gcode::write_gcode(&self.doc, &job, &self.output_opts()));
        // Marlin and G-code personalizzato speak their own G-code
        let g = crate::devicetypes::flavor_gcode(&g, &self.doc.device);
        (job, g)
    }

    /// A job for a test document (Test intervallo / Test materiale): everything in it is cut,
    /// with the project's start-from and origin settings.
    pub fn test_job(&self, doc: &Document) -> (Job, String) {
        let opts = gcode::JobOptions { selected_only: false, ..self.job_opts.clone() };
        let job = gcode::plan(doc, &[], &opts);
        let g = crate::devicetypes::flavor_gcode(&gcode::write_gcode(doc, &job, &opts), &doc.device);
        (job, g)
    }

    pub fn preview_test(&mut self, doc: Document) {
        let (job, _) = self.test_job(&doc);
        self.preview = Some(Preview::new(job, Some(doc), &self.doc));
    }

    pub fn frame_test(&mut self, doc: &Document) {
        let opts = gcode::JobOptions { selected_only: false, ..self.job_opts.clone() };
        let job = gcode::plan(doc, &[], &opts);
        if job.bounds.is_none() {
            self.status = tr("Niente da inquadrare.").into();
            return;
        }
        let lines = gcode::frame_gcode(doc, &job, &opts, self.jog_speed, &self.frame_power());
        self.send_lines(lines);
    }

    pub fn start_test(&mut self, doc: &Document) {
        let (job, g) = self.test_job(doc);
        self.send_job(job, g);
    }

    pub fn save_test_gcode(&mut self, doc: &Document, name: &str) {
        let (job, g) = self.test_job(doc);
        self.write_gcode_file(job, g, name);
    }

    pub fn pause_toggle(&mut self) {
        self.laser.send(Cmd::Realtime(if self.paused { b'~' } else { b'!' }));
        self.paused = !self.paused;
    }

    pub fn stop_job(&mut self) {
        if crate::devicetypes::kind(&self.doc.device) == crate::devicetypes::Kind::Galvo {
            std::thread::spawn(|| {
                let _ = crate::galvo::stop();
            });
        }
        self.laser.send(Cmd::StopJob);
        self.paused = false;
    }

    /// Send the job to a Ruida controller over the network (*untested*).
    fn send_ruida(&mut self, job: &Job) {
        let ip = self.doc.device.ruida.ip.trim().to_string();
        if ip.is_empty() {
            self.status = tr("Manca l'indirizzo IP del controller Ruida (Impostazioni periferica): usa Salva per avere il file .rd da caricare con la chiavetta.").into();
            return;
        }
        let data = crate::devicetypes::ruida_file(&self.doc, job, &self.output_opts());
        let magic = self.doc.device.ruida.magic;
        let (tx, rx) = std::sync::mpsc::channel();
        self.device_job = Some(rx);
        self.status = trf("Invio del lavoro al Ruida {}…", &[&ip]);
        std::thread::spawn(move || {
            let r = crate::devicetypes::ruida_send(&ip, magic, &data);
            let _ = tx.send(match r {
                Ok(()) => tr("Lavoro inviato al controller Ruida").to_string(),
                Err(e) => trf("Invio al Ruida non riuscito: {}", &[&e]),
            });
        });
    }

    /// Send the job to a galvo board over USB (*untested*).
    fn send_galvo(&mut self, job: &Job) {
        let packets = crate::devicetypes::jcz_packets(&crate::devicetypes::galvo_list(&self.doc, job));
        let (tx, rx) = std::sync::mpsc::channel();
        self.device_job = Some(rx);
        self.status = tr("Invio del lavoro al laser Galvo…").into();
        std::thread::spawn(move || {
            let r = crate::galvo::run_job(packets, |_, _| {});
            let _ = tx.send(match r {
                Ok(()) => tr("Lavoro inviato al laser Galvo").to_string(),
                Err(e) => trf("Invio al Galvo non riuscito: {}", &[&e]),
            });
        });
    }

    pub fn save_gcode(&mut self) {
        crate::barcode::refresh_variable(self);
        let (job, g) = self.job_gcode();
        self.write_gcode_file(job, g, "design.gc");
    }

    pub fn write_gcode_file(&mut self, job: Job, g: String, name: &str) {
        if job.moves.is_empty() {
            self.status = tr("Niente da emettere: aggiungi forme su un livello con Emissione attiva.").into();
            return;
        }
        // a Ruida laser takes .rd files (the panel can run them from a USB stick)
        if crate::devicetypes::kind(&self.doc.device) == crate::devicetypes::Kind::Ruida {
            let opts = self.output_opts();
            let data = crate::devicetypes::ruida_file(&self.doc, &job, &opts);
            let rd = name.rsplit_once('.').map(|(b, _)| format!("{b}.rd")).unwrap_or_else(|| format!("{name}.rd"));
            let Some(p) = rfd::FileDialog::new().add_filter("Ruida", &["rd"]).set_file_name(rd).save_file() else { return };
            match std::fs::write(&p, data) {
                Ok(()) => self.status = trf("File Ruida salvato in {}", &[&p.display()]),
                Err(e) => self.status = trf("Impossibile salvare il file: {}", &[&e]),
            }
            return;
        }
        if crate::devicetypes::kind(&self.doc.device) == crate::devicetypes::Kind::Galvo {
            self.status = tr("I laser Galvo ricevono il lavoro direttamente via USB: usa Avvia.").into();
            return;
        }
        let Some(p) = rfd::FileDialog::new().add_filter("G-code", &["gc", "nc", "gcode"]).set_file_name(name).save_file() else { return };
        match std::fs::write(&p, g) {
            Ok(()) => self.status = trf("G-code salvato in {}", &[&p.display()]),
            Err(e) => self.status = trf("Impossibile salvare il G-code: {}", &[&e]),
        }
    }

    pub fn start_job(&mut self) {
        // "Ignora il pulsante Avvio se il monitor è spento / inattivo": a start that comes while
        // the window isn't in front (screen asleep, another app active) is ignored
        if self.prefs.ignore_start_when_monitor_off && !self.window_focused {
            self.status = tr("Avvio ignorato: la finestra di RayEtch non è attiva").into();
            return;
        }
        // "Abilita la lista di controllo lavori" (device settings): each item must be ticked first
        let d = &self.doc.device;
        if d.job_checklist_on && !d.job_checklist.is_empty() && self.checklist.is_none() {
            self.checklist = Some(vec![false; d.job_checklist.len()]);
            return;
        }
        self.start_job_now();
    }

    /// What could go wrong with the job as placed: in Coordinate assolute, shapes outside the
    /// work area (GRBL then stops with ALARM:2 and the job is lost).
    pub fn start_problem(&self) -> Option<String> {
        let opts = self.output_opts();
        if opts.start_from != gcode::StartFrom::AbsoluteCoords {
            return None;
        }
        let job = self.plan_job();
        let b = job.bounds?;
        let (w, h) = (self.doc.device.width, self.doc.device.height);
        let tol = 0.01;
        (b.min[0] < -tol || b.min[1] < -tol || b.max[0] > w + tol || b.max[1] > h + tol).then(|| {
            trf("Il lavoro esce dall'area di lavoro ({} × {} mm): con Coordinate assolute il laser si fermerebbe con un allarme. Sposta le forme dentro l'area, oppure usa Posizione corrente / Origine utente.", &[&format!("{w:.0}"), &format!("{h:.0}")])
        })
    }

    /// Start the job without the checklist (it has been ticked, or is off).
    pub fn start_job_now(&mut self) {
        // a galvo frames first, then starts from the live framing window ("Require framing
        // before start", Galvo Framing guide)
        if crate::devicetypes::kind(&self.doc.device) == crate::devicetypes::Kind::Galvo && self.doc.device.frame_before_start && self.live_frame.is_none() {
            self.open_live_frame();
            return;
        }
        // a job that would leave the work area: said first, the person chooses (Job Control
        // guide: "LightBurn may give you a warning message")
        if self.start_warning.is_none() {
            if let Some(m) = self.start_problem() {
                self.start_warning = Some(m);
                return;
            }
        }
        self.start_warning = None;
        // codes with variable text show the counter, the CSV row and the clock as they are now
        crate::barcode::refresh_variable(self);
        let (job, g) = self.job_gcode();
        self.send_job(job, g);
    }

    pub fn send_job(&mut self, job: Job, g: String) {
        if job.moves.is_empty() {
            self.status = tr("Niente da incidere: aggiungi forme su un livello con Emissione attiva.").into();
            return;
        }
        // Ruida (network) and Galvo (USB) aren't on the serial connection: a thread of their own
        match crate::devicetypes::kind(&self.doc.device) {
            crate::devicetypes::Kind::Ruida => return self.send_ruida(&job),
            crate::devicetypes::Kind::Galvo => return self.send_galvo(&job),
            crate::devicetypes::Kind::NoMachine => {
                self.status = tr("«Nessuna macchina» è un segnaposto: scegli un laser vero in Periferiche, oppure usa Salva G-code.").into();
                return;
            }
            _ => {}
        }
        if self.connected.is_none() {
            self.status = tr("Nessun laser trovato: collegalo con il cavo USB oppure usa Salva G-code.").into();
            self.right_tab = RightTab::Laser;
            // "Riproduci il suono dell'errore se l'invio del file fallisce"
            if self.prefs.error_sound_on_send_fail {
                error_sound();
            }
            return;
        }
        if self.job_progress.is_some() {
            self.status = tr("Un lavoro è già in corso: attendi che finisca o fermalo.").into();
            return;
        }
        let lines = crate::gcode::sendable_lines(&g);
        let n = lines.len();
        let sim = crate::gcode::Job::sim_for(&self.doc);
        let line_secs = crate::gcode::line_seconds(&lines, &sim);
        self.laser.send(Cmd::Lines(lines, true));
        self.job_view = Some((job.start, self.output_opts().start_from, self.head_pos));
        self.job_progress = Some((0, 1));
        self.job_timer = Some(JobTimer::new(job.estimate_seconds_sim(&sim), &line_secs));
        self.paused = false;
        self.status = tr("Lavoro avviato").into();
        // "Avanzamento automatico": the next job gets the next number / CSV row
        // (MainWindow::SendShapesTo → VariableTextManager::NextPage)
        if self.doc.vars.auto_advance {
            self.doc.vars.next();
            crate::barcode::refresh_variable(self);
        }
        // "Salva registro lavori": one line per job in joblog.csv beside the settings
        if self.prefs.save_job_log {
            let secs = job.estimate_seconds_sim(&crate::gcode::Job::sim_for(&self.doc));
            let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| tr("(senza nome)").to_string());
            write_job_log(&name, secs, n);
        }
    }

    pub fn run_gcode_file(&mut self) {
        if self.connected.is_none() {
            self.status = tr("Nessun laser trovato: collegalo con il cavo USB.").into();
            return;
        }
        if self.job_progress.is_some() {
            self.status = tr("Un lavoro è già in corso: attendi che finisca o fermalo.").into();
            return;
        }
        if let Some(p) = rfd::FileDialog::new().add_filter("G-code", &["gc", "nc", "gcode", "txt"]).pick_file() {
            if let Ok(s) = std::fs::read_to_string(&p) {
                let lines = crate::gcode::sendable_lines(&s);
                let line_secs = crate::gcode::line_seconds(&lines, &crate::gcode::Job::sim_for(&self.doc));
                self.laser.send(Cmd::Lines(lines, true));
                self.job_progress = Some((0, 1));
                // a G-code file has no plan: its lines' own times make the estimate
                self.job_timer = Some(JobTimer::new(0.0, &line_secs));
                self.status = trf("In esecuzione {}", &[&p.display()]);
            }
        }
    }

    fn frame_power(&self) -> String {
        gcode::frame_power_s(self.doc.device.laser_frame, self.doc.device.s_max)
    }

    pub fn frame_job(&mut self) {
        // a galvo frames with its red dot, in the live framing window
        if crate::devicetypes::kind(&self.doc.device) == crate::devicetypes::Kind::Galvo {
            self.open_live_frame();
            return;
        }
        let job = self.plan_job();
        if job.bounds.is_none() {
            self.status = tr("Niente da inquadrare.").into();
            return;
        }
        let lines = self.rotary_axis_lines(gcode::frame_gcode(&self.doc, &job, &self.output_opts(), self.jog_speed, &self.frame_power()));
        let lines = self.flavor_lines(lines);
        self.frame_lines(lines);
    }

    /// Lines sent to the laser in the device type's G-code (Marlin, custom).
    fn flavor_lines(&self, lines: Vec<String>) -> Vec<String> {
        if crate::devicetypes::kind(&self.doc.device) == crate::devicetypes::Kind::Grbl {
            return lines;
        }
        crate::devicetypes::flavor_gcode(&lines.join("\n"), &self.doc.device).lines().filter(|l| !l.trim().is_empty()).map(|l| l.to_string()).collect()
    }

    /// Trace the rubber-band outline around the shapes (beam at 1%), at the Move panel speed.
    pub fn frame_outline_job(&mut self) {
        let job = self.plan_job();
        if crate::devicetypes::kind(&self.doc.device) == crate::devicetypes::Kind::Galvo {
            self.open_live_frame();
            if let Some(lf) = self.live_frame.as_mut() {
                lf.style = crate::framing::Style::Hull;
                lf.dirty = true;
            }
            return;
        }
        let lines = gcode::outline_frame_gcode(&self.doc, &job, &self.output_opts(), self.jog_speed, &self.frame_power());
        if lines.is_empty() {
            self.status = tr("Niente da inquadrare.").into();
            return;
        }
        let lines = self.flavor_lines(lines);
        self.frame_lines(lines);
    }

    /// Automatic connection: while no laser answers, try the chosen port (or every port when
    /// "Automatica" is chosen) one at a time; keep a port only when GRBL answers on it.
    pub fn auto_connect(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() {
            return;
        }
        // "Nessuna macchina", Ruida (network) and Galvo (USB) aren't found on serial ports
        if !crate::devicetypes::is_serial_gcode(&self.doc.device) {
            return;
        }
        let now = Instant::now();
        let ac = &mut self.autocon;
        if let Some(dl) = ac.verify_deadline {
            if ac.verified {
                ac.verify_deadline = None;
            } else if now >= dl {
                ac.verify_deadline = None;
                ac.quiet = true;
                self.laser.send(Cmd::Disconnect);
            } else {
                ctx.request_repaint_after(dl - now);
            }
            return;
        }
        if let Some(c) = &self.connected {
            // the person picked another port: move to it
            if !self.port_sel.is_empty() && *c != self.port_sel && !ac.pending {
                ac.pending = true;
                ac.quiet = true;
                ac.next_try = now;
                self.laser.send(Cmd::Disconnect);
            }
            return;
        }
        if ac.pending {
            return;
        }
        if now < ac.next_try {
            ctx.request_repaint_after(ac.next_try - now);
            return;
        }
        // the background list of ports isn't ready yet (just started): look again shortly
        if ac.queue.is_empty() && !crate::laser::ports_ready() {
            ac.next_try = now + AUTOCONNECT_NEXT;
            ctx.request_repaint_after(AUTOCONNECT_NEXT);
            return;
        }
        if ac.queue.is_empty() {
            self.ports = crate::laser::list_ports();
            ac.queue = auto_port_order(&self.port_sel, &self.ports);
            // every port the system knows is USB is tried too, whatever its name (Linux and
            // Windows name them differently from macOS)
            if self.port_sel.is_empty() {
                let usb = crate::laser::usb_ports();
                // Windows names every port COMn, so all were tried, Bluetooth ones too, whose
                // opening can hang for seconds: with USB ports present, only those are tried
                if cfg!(windows) && !usb.is_empty() {
                    ac.queue.retain(|p| usb.contains(p));
                }
                for p in usb {
                    if !ac.queue.contains(&p) && !auto_port_excluded(&p) {
                        ac.queue.push(p);
                    }
                }
            }
            if ac.queue.is_empty() {
                ac.next_try = now + AUTOCONNECT_RETRY;
                self.machine_state = tr("In cerca del laser…").into();
                ctx.request_repaint_after(AUTOCONNECT_RETRY);
                return;
            }
        }
        let p = ac.queue.remove(0);
        ac.pending = true;
        ac.quiet = true;
        self.machine_state = tr("In cerca del laser…").into();
        let proto = match crate::devicetypes::kind(&self.doc.device) {
            crate::devicetypes::Kind::Marlin => crate::laser::Proto::Marlin,
            crate::devicetypes::Kind::Custom if self.doc.device.custom_gcode.ping_pong => crate::laser::Proto::PingPong,
            _ => crate::laser::Proto::Grbl,
        };
        self.laser.send(Cmd::Protocol(proto));
        self.laser.send(Cmd::Connect(p, self.doc.device.baud));
    }

    /// Right-click on Periferiche: drop the connection and look for the laser again at once.
    pub fn reconnect_laser(&mut self) {
        self.laser.send(Cmd::Disconnect);
        self.autocon.queue.clear();
        self.autocon.pending = false;
        self.autocon.verified = false;
        self.autocon.verify_deadline = None;
        self.autocon.quiet = true;
        self.autocon.next_try = Instant::now() + AUTOCONNECT_NEXT;
        self.connected = None;
        self.job_progress = None;
        self.status = tr("Ricollegamento al laser…").into();
        self.machine_state = tr("In cerca del laser…").into();
    }

    pub fn send_lines(&mut self, lines: Vec<String>) {
        if self.connected.is_none() {
            self.status = tr("Nessun laser collegato.").into();
            return;
        }
        // during a job these lines would wait behind it and run when it ends (a jog, a frame,
        // Home…): refused instead, as the original greys these out while the laser is busy
        if self.job_progress.is_some() {
            self.status = tr("Lavoro in corso: i comandi manuali tornano disponibili quando finisce o lo fermi.").into();
            return;
        }
        self.laser.send(Cmd::Lines(lines, false));
    }

    pub fn jog(&mut self, dx: f64, dy: f64) {
        self.send_lines(vec![crate::gcode::jog_line(false, dx, dy, self.jog_speed)]);
    }

    pub fn poll_laser(&mut self) {
        // the answer of a Ruida / Galvo send
        if let Some(rx) = &self.device_job {
            if let Ok(m) = rx.try_recv() {
                self.status = m.clone();
                self.push_console(m);
                self.device_job = None;
            }
        }
        // Linux refused the Galvo board: offer to open it up. "Più tardi" isn't remembered here:
        // the board is only opened when the person asks, never by a search going round
        if let Some(node) = crate::galvo::take_denied() {
            let m = trf("RayEtch non ha il permesso di usare {}: premi «Consenti l'accesso al laser».", &[&node]);
            if self.console.last() != Some(&m) {
                self.console.push(m.clone());
            }
            self.status = m;
            if self.port_access_job.is_none() {
                self.port_denied = Some(node);
            }
        }
        for ev in self.laser.poll() {
            match ev {
                Ev::Connected(n) => {
                    self.connected = Some(n);
                    self.autocon.pending = false;
                    self.autocon.verified = false;
                    self.autocon.verify_deadline = Some(Instant::now() + AUTOCONNECT_VERIFY);
                }
                Ev::Disconnected(m) => {
                    let ac = &mut self.autocon;
                    let was_real = ac.verified;
                    ac.pending = false;
                    ac.verified = false;
                    ac.verify_deadline = None;
                    if was_real {
                        ac.queue.clear();
                    }
                    ac.next_try = Instant::now() + if ac.queue.is_empty() && !was_real { AUTOCONNECT_RETRY } else { AUTOCONNECT_NEXT };
                    let quiet = std::mem::replace(&mut ac.quiet, false) && !was_real;
                    self.connected = None;
                    self.job_progress = None;
                    if quiet {
                        self.machine_state = tr("In cerca del laser…").into();
                    } else {
                        self.console.push(m.clone());
                        self.machine_state = tr("Scollegato").into();
                        self.status = m;
                    }
                }
                Ev::PortDenied(port) => {
                    // Linux refused the port: keep looking, and offer to open it up (device_ui)
                    let ac = &mut self.autocon;
                    ac.pending = false;
                    ac.quiet = false;
                    ac.next_try = Instant::now() + if ac.queue.is_empty() { AUTOCONNECT_RETRY } else { AUTOCONNECT_NEXT };
                    self.connected = None;
                    let m = trf("RayEtch non ha il permesso di usare {}: premi «Consenti l'accesso al laser».", &[&port]);
                    if self.console.last() != Some(&m) {
                        self.console.push(m.clone());
                    }
                    self.status = m;
                    self.machine_state = tr("Laser non accessibile").into();
                    if !self.port_access_later.contains(&port) && self.port_access_job.is_none() {
                        self.port_denied = Some(port);
                    }
                }
                Ev::PortProblem(m) => {
                    // the port couldn't be opened for a reason the person can fix: say it once,
                    // in the status bar and the console, and keep looking on the other ports
                    let ac = &mut self.autocon;
                    ac.pending = false;
                    ac.quiet = false;
                    ac.next_try = Instant::now() + if ac.queue.is_empty() { AUTOCONNECT_RETRY } else { AUTOCONNECT_NEXT };
                    self.connected = None;
                    if self.console.last() != Some(&m) {
                        self.console.push(m.clone());
                    }
                    self.status = m;
                    self.machine_state = tr("Laser non accessibile").into();
                }
                Ev::Received(l) => {
                    // "$n=value" answers to $$ fill Impostazioni macchina while it is open
                    if l.starts_with('$') {
                        self.machine_setting_received(&l);
                    }
                    // Elenco file: the listing's lines
                    self.files_received(&l);
                    let low = l.to_ascii_lowercase();
                    if !self.autocon.verified && (low.contains("grbl") || low.starts_with('<') || low == "ok" || low.contains("marlin") || low.starts_with("ok ")) {
                        self.mark_laser_found();
                    }
                    self.push_console(format!("< {l}"))
                }
                Ev::Sent(l) => self.push_console(format!("> {l}")),
                Ev::Progress(a, b) => self.job_progress = Some((a, b.max(1))),
                // Inquadra continuamente: the frame ended, it goes again
                Ev::JobDone(_) if self.frame_loop.is_some() => {
                    if let Some(l) = self.frame_loop.clone() {
                        self.laser.send(Cmd::Lines(l, true));
                    }
                }
                Ev::JobDone(errors) => {
                    self.job_progress = None;
                    self.paused = false;
                    let m: String = if errors == 0 { tr("Lavoro terminato").into() } else { trf("Lavoro terminato con {} errori: vedi la Console", &[&errors]) };
                    self.status = m.clone();
                    self.push_console(m);
                }
                Ev::JobFailed(m) => {
                    self.job_progress = None;
                    self.paused = false;
                    self.status = m.clone();
                    self.push_console(m);
                }
                Ev::Status { state, pos, work, z } => {
                    if z.is_some() {
                        self.head_z = z;
                    }
                    if !self.autocon.verified {
                        self.mark_laser_found();
                    }
                    // Pausa / Riprendi follow the laser itself: a hold from its own button, or the
                    // door opened ("Door opened - automatically paused.", MainWindow::timerEvent)
                    if self.job_progress.is_some() {
                        if state.starts_with("Door") && !self.paused {
                            self.status = tr("Sportello aperto: lavoro in pausa automatica.").into();
                        }
                        if state.starts_with("Hold") || state.starts_with("Door") {
                            self.paused = true;
                        } else if state.starts_with("Run") {
                            self.paused = false;
                        }
                    }
                    self.machine_state = state;
                    // "Coordinate della macchina" (device settings): show the machine position;
                    // off, the work position
                    let pos = if self.doc.device.machine_coords { pos.or(work) } else { work.or(pos) };
                    if pos.is_some() {
                        self.head_pos = pos;
                    }
                }
            }
        }
    }

    fn mark_laser_found(&mut self) {
        let Some(n) = self.connected.clone() else { return };
        self.autocon.verified = true;
        self.autocon.verify_deadline = None;
        self.autocon.quiet = false;
        self.autocon.queue.clear();
        self.console.push(trf("Collegato a {}", &[&n]));
        self.status = trf("Collegato a {}", &[&n]);
        self.machine_state = tr("Collegato").into();
        // "Home automatico al collegamento"
        if self.doc.device.auto_home {
            self.push_console(tr("Home automatico all'avvio ($H)").into());
            self.send_lines(vec![crate::gcode::HOME_CMD.into()]);
        }
    }

    pub fn push_console(&mut self, l: String) {
        self.console.push(l);
        if self.console.len() > 2000 {
            self.console.drain(..500);
        }
    }

    // ---------- edit ----------

    pub fn selected_shapes(&self) -> Vec<Shape> {
        self.doc.shapes.iter().filter(|s| self.selection.contains(&s.id)).cloned().collect()
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint_now();
        let sel = self.selection.clone();
        self.doc.shapes.retain(|s| !sel.contains(&s.id));
        self.selection.clear();
    }

    pub fn copy(&mut self) {
        self.clipboard = self.selected_shapes();
        // "Usa appunti di sistema": the copy also goes on the system clipboard, so another
        // RayEtch window can paste it
        if self.prefs.use_system_clipboard && !self.clipboard.is_empty() {
            if let Ok(json) = serde_json::to_string(&self.clipboard) {
                self.clip_out = Some(format!("{CLIP_MARK}{json}"));
            }
        }
    }

    pub fn cut(&mut self) {
        self.copy();
        self.delete_selection();
    }

    pub fn paste(&mut self, offset: f64) {
        if self.clipboard.is_empty() {
            return;
        }
        self.checkpoint_now();
        let mut ids = Vec::new();
        // pasted copies get their own group ids, so they don't join the originals' groups
        let mut remap: std::collections::HashMap<u64, u64> = std::collections::HashMap::new();
        for mut s in self.clipboard.clone() {
            s.id = 0;
            s.tx += offset;
            s.ty -= offset;
            for g in s.groups.iter_mut() {
                let new = *remap.entry(*g).or_insert_with(|| self.doc.alloc_id());
                *g = new;
            }
            ids.push(self.doc.add_shape(s));
        }
        self.selection = ids;
    }

    pub fn duplicate(&mut self) {
        self.copy();
        self.paste(0.0);
        self.status = tr("Duplicato (le copie sono sopra gli originali)").into();
    }

    pub fn select_all(&mut self) {
        self.selection = self.doc.shapes.iter().map(|s| s.id).collect();
    }

    pub fn transform_selection(&mut self, f: impl Fn(&mut Shape, BBox)) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint_now();
        let b = self.doc.bbox_of(&self.selection);
        let sel = self.selection.clone();
        // locked shapes ("Blocca le forme selezionate") stay as they are
        for s in self.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id) && !s.locked) {
            f(s, b);
        }
    }

    pub fn mirror(&mut self, horizontal: bool) {
        self.transform_selection(|s, b| s.mirror(horizontal, b.center()));
    }

    pub fn rotate_sel(&mut self, deg: f64) {
        self.transform_selection(|s, b| s.rotate_about(deg, b.center()));
    }

    // ---------- groups and arranging (Core_Arrange, MainWindow::on_actionGroup) ----------

    /// Every shape that moves with `id`: the whole outermost group, or the shape alone.
    pub fn group_members(&self, id: u64) -> Vec<u64> {
        match self.doc.find(id).and_then(|s| s.groups.first().copied()) {
            Some(g) => self.doc.shapes.iter().filter(|s| s.groups.first() == Some(&g)).map(|s| s.id).collect(),
            None => vec![id],
        }
    }

    /// Add shape ids to a selection list, expanded to whole groups, keeping the order of picking.
    pub fn expand_into(&self, ids: &[u64], into: &mut Vec<u64>) {
        for id in ids {
            for m in self.group_members(*id) {
                if let Some(i) = into.iter().position(|x| *x == m) {
                    into.remove(i);
                }
                into.push(m);
            }
        }
    }

    /// The selected objects in picking order: a group counts as one object.
    /// The last one is the reference for alignment (Core_Arrange::AlignX 0x1007170cc).
    pub fn selection_items(&self) -> Vec<Vec<u64>> {
        let mut items: Vec<(Option<u64>, Vec<u64>)> = Vec::new();
        for id in &self.selection {
            let Some(s) = self.doc.find(*id) else { continue };
            let key = s.groups.first().copied();
            match key.and_then(|k| items.iter().position(|(g, _)| *g == Some(k))) {
                Some(i) => {
                    // a later pick of the same group moves it to the end
                    let mut it = items.remove(i);
                    it.1.push(*id);
                    items.push(it);
                }
                None => items.push((key, vec![*id])),
            }
        }
        items.into_iter().map(|(_, v)| v).collect()
    }

    fn move_ids(&mut self, ids: &[u64], dx: f64, dy: f64) {
        for s in self.doc.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.tx += dx;
            s.ty += dy;
        }
    }

    /// Group the selected objects (needs 2 or more, MainWindow::on_actionGroup_triggered 0x10067c0d0).
    pub fn group(&mut self) {
        let items = self.selection_items();
        if items.len() < 2 {
            self.status = tr("Seleziona almeno 2 oggetti da raggruppare.").into();
            return;
        }
        self.checkpoint_now();
        let gid = self.doc.alloc_id();
        let sel = self.selection.clone();
        for s in self.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
            s.groups.insert(0, gid);
        }
        self.status = trf("Raggruppati {} oggetti", &[&items.len()]);
    }

    /// Split the selected groups one level (MainWindow::on_actionUngroup_triggered 0x10067c1a0).
    pub fn ungroup(&mut self) {
        let sel = self.selection.clone();
        if !self.doc.shapes.iter().any(|s| sel.contains(&s.id) && !s.groups.is_empty()) {
            self.status = tr("Nessun gruppo selezionato.").into();
            return;
        }
        self.checkpoint_now();
        for s in self.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
            if !s.groups.is_empty() {
                s.groups.remove(0);
            }
        }
        self.status = tr("Gruppo separato").into();
    }

    /// Align to the last selected object. 0 left, 1 right, 2 top, 3 bottom,
    /// 4 horizontal centres, 5 vertical centres, 6 centres (Core_Arrange::AlignX/AlignY/AlignXY).
    pub fn align(&mut self, how: u8) {
        let items = self.selection_items();
        if items.len() < 2 {
            self.status = tr("Seleziona almeno 2 oggetti: si allineano all'ultimo selezionato.").into();
            return;
        }
        self.checkpoint_now();
        let r = self.doc.bbox_of(items.last().unwrap());
        for it in &items[..items.len() - 1] {
            let b = self.doc.bbox_of(it);
            let (dx, dy) = match how {
                0 => (r.min[0] - b.min[0], 0.0),
                1 => (r.max[0] - b.max[0], 0.0),
                2 => (0.0, r.max[1] - b.max[1]),
                3 => (0.0, r.min[1] - b.min[1]),
                4 => (r.center()[0] - b.center()[0], 0.0),
                5 => (0.0, r.center()[1] - b.center()[1]),
                _ => (r.center()[0] - b.center()[0], r.center()[1] - b.center()[1]),
            };
            self.move_ids(it, dx, dy);
        }
    }

    /// Distribute 3 or more objects (Core_Arrange::Distribute 0x1007164c8). `axis` 0 = X, 1 = Y.
    /// spaced: equal gaps between objects; otherwise equal steps between centres.
    pub fn distribute(&mut self, axis: usize, spaced: bool) {
        let items = self.selection_items();
        if items.len() < 3 {
            self.status = tr("Seleziona almeno 3 oggetti da distribuire.").into();
            return;
        }
        self.checkpoint_now();
        let mut boxes: Vec<(Vec<u64>, BBox)> = items.into_iter().map(|it| { let b = self.doc.bbox_of(&it); (it, b) }).collect();
        let n = boxes.len();
        if spaced {
            boxes.sort_by(|a, b| a.1.min[axis].partial_cmp(&b.1.min[axis]).unwrap());
            let mut all = BBox::empty();
            for (_, b) in &boxes {
                all.union(b);
            }
            let total: f64 = boxes.iter().map(|(_, b)| b.max[axis] - b.min[axis]).sum();
            let gap = ((all.max[axis] - all.min[axis]) - total) / (n - 1) as f64;
            let mut pos = boxes[0].1.max[axis] + gap;
            for (ids, b) in boxes.iter().skip(1).take(n - 2) {
                let d = pos - b.min[axis];
                if axis == 0 { self.move_ids(ids, d, 0.0) } else { self.move_ids(ids, 0.0, d) }
                pos += (b.max[axis] - b.min[axis]) + gap;
            }
        } else {
            boxes.sort_by(|a, b| a.1.center()[axis].partial_cmp(&b.1.center()[axis]).unwrap());
            let first = boxes[0].1.center()[axis];
            let step = (boxes[n - 1].1.center()[axis] - first) / (n - 1) as f64;
            for (i, (ids, b)) in boxes.iter().enumerate().skip(1).take(n - 2) {
                let d = first + step * i as f64 - b.center()[axis];
                if axis == 0 { self.move_ids(ids, d, 0.0) } else { self.move_ids(ids, 0.0, d) }
            }
        }
    }

    /// Make every selected object as wide (`axis` 0) or as tall (`axis` 1) as the last selected one
    /// (Core_Arrange::MakeSameWidth 0x100715fac / MakeSameHeight 0x100716230). Each object scales
    /// about its own centre (UndoScaleShapes 0x100119294); with Shift held the other side follows.
    pub fn make_same_size(&mut self, axis: usize, proportional: bool) {
        let items = self.selection_items();
        if items.len() < 2 {
            self.status = tr("Seleziona almeno 2 oggetti: prendono la misura dell'ultimo selezionato.").into();
            return;
        }
        let r = self.doc.bbox_of(items.last().unwrap());
        let target = if axis == 0 { r.w() } else { r.h() };
        self.checkpoint_now();
        for it in &items {
            let b = self.doc.bbox_of(it);
            let mut size = if axis == 0 { b.w() } else { b.h() };
            // a zero-size object is left as it is
            if size.abs() < SAME_SIZE_MIN {
                size = target;
            }
            let f = target / size;
            let (fx, fy) = match (axis, proportional) {
                (_, true) => (f, f),
                (0, false) => (f, 1.0),
                _ => (1.0, f),
            };
            if fx == 1.0 && fy == 1.0 {
                continue;
            }
            let c = b.center();
            for s in self.doc.shapes.iter_mut().filter(|s| it.contains(&s.id)) {
                s.scale_about(fx, fy, c);
            }
        }
        self.status = if axis == 0 { tr("Stessa larghezza").into() } else { tr("Stessa altezza").into() };
    }

    /// The outlines the Offset dialog works on: all selected objects together, or each object on
    /// its own when they overlap (OffsetDialog::DetectIntersections → Offsetter::ComputeIndividually).
    fn offset_sources(&self) -> (Vec<Vec<Polyline>>, bool) {
        let items = self.selection_items();
        let mut per_item: Vec<Vec<Polyline>> = Vec::new();
        let mut boxes: Vec<BBox> = Vec::new();
        for it in &items {
            let mut paths = Vec::new();
            for s in self.doc.shapes.iter().filter(|s| it.contains(&s.id)) {
                if !matches!(s.geom, Geometry::Image { .. }) {
                    paths.extend(s.world_paths());
                }
            }
            if !paths.is_empty() {
                boxes.push(self.doc.bbox_of(it));
                per_item.push(paths);
            }
        }
        // overlap: two objects whose boxes cross without one holding the other (estimated test)
        let mut overlap = false;
        for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                let (a, b) = (&boxes[i], &boxes[j]);
                if a.intersects(b) && !a.contains(b) && !b.contains(a) {
                    overlap = true;
                }
            }
        }
        if overlap {
            (per_item, true)
        } else {
            (vec![per_item.concat()], false)
        }
    }

    /// Open the Offset dialog (MainWindow::on_actionOffset_triggered 0x10067e2a4).
    pub fn open_offset(&mut self) {
        let (src, overlap) = self.offset_sources();
        if src.iter().all(|g| g.is_empty()) {
            self.status = tr("Seleziona una o più forme da cui creare l'offset.").into();
            return;
        }
        self.offset_overlap = overlap;
        self.offset_open = true;
        self.update_offset_preview();
    }

    pub fn update_offset_preview(&mut self) {
        let (src, _) = self.offset_sources();
        self.offset_preview = crate::offset::offset_all(&src, &self.offset_settings);
    }

    /// OK in the Offset dialog (MainWindow::FinalizeOffset 0x10067e348): add the results on the
    /// layer most used by the originals, then delete originals / select results if asked.
    pub fn commit_offset(&mut self) {
        self.offset_open = false;
        self.update_offset_preview();
        let results = std::mem::take(&mut self.offset_preview);
        if results.is_empty() {
            self.status = tr("L'offset non ha prodotto forme.").into();
            return;
        }
        // Offsetter::GetMostUsedCutSetting 0x10026da00
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for s in self.doc.shapes.iter().filter(|s| self.selection.contains(&s.id)) {
            *counts.entry(s.layer).or_default() += 1;
        }
        let layer = counts.into_iter().max_by_key(|(l, n)| (*n, std::cmp::Reverse(*l))).map(|(l, _)| l).unwrap_or(self.current_layer);
        self.checkpoint_now();
        let mut new_ids = Vec::new();
        for subpaths in results {
            new_ids.push(self.doc.add_shape(Shape::new(0, Geometry::Path { subpaths }, layer, 0.0, 0.0)));
        }
        if self.offset_settings.delete_originals {
            let sel = self.selection.clone();
            self.doc.shapes.retain(|s| !sel.contains(&s.id));
            self.selection.clear();
        }
        if self.offset_settings.select_results {
            self.selection = new_ids.clone();
        }
        self.clean_selection();
        self.status = trf("Offset: create {} forme", &[&new_ids.len()]);
    }

    pub fn cancel_offset(&mut self) {
        self.offset_open = false;
        self.offset_preview.clear();
    }

    /// Pack the objects edge to edge around the last selected one (Core_Arrange::MoveTogether
    /// 0x1007152b4). `axis` 0 = horizontally, 1 = vertically.
    pub fn move_together(&mut self, axis: usize) {
        let items = self.selection_items();
        if items.len() < 2 {
            self.status = tr("Seleziona almeno 2 oggetti.").into();
            return;
        }
        self.checkpoint_now();
        let r = self.doc.bbox_of(items.last().unwrap());
        let rc = r.center()[axis];
        let mut before: Vec<(Vec<u64>, BBox)> = Vec::new();
        let mut after: Vec<(Vec<u64>, BBox)> = Vec::new();
        for it in &items[..items.len() - 1] {
            let b = self.doc.bbox_of(it);
            if b.center()[axis] < rc { before.push((it.clone(), b)) } else { after.push((it.clone(), b)) }
        }
        after.sort_by(|a, b| a.1.center()[axis].partial_cmp(&b.1.center()[axis]).unwrap());
        before.sort_by(|a, b| b.1.center()[axis].partial_cmp(&a.1.center()[axis]).unwrap());
        let mut edge = r.max[axis];
        for (ids, b) in &after {
            let d = edge - b.min[axis];
            if axis == 0 { self.move_ids(ids, d, 0.0) } else { self.move_ids(ids, 0.0, d) }
            edge += b.max[axis] - b.min[axis];
        }
        let mut edge = r.min[axis];
        for (ids, b) in &before {
            let d = edge - b.max[axis];
            if axis == 0 { self.move_ids(ids, d, 0.0) } else { self.move_ids(ids, 0.0, d) }
            edge -= b.max[axis] - b.min[axis];
        }
    }

    pub fn center_on_page(&mut self) {
        let page = [self.doc.device.width / 2.0, self.doc.device.height / 2.0];
        self.transform_selection(|s, b| {
            let c = b.center();
            s.tx += page[0] - c[0];
            s.ty += page[1] - c[1];
        });
    }

    pub fn set_layer_of_selection(&mut self, layer: usize) {
        if self.selection.is_empty() {
            self.current_layer = layer;
            self.status = trf("Le nuove forme vanno sul livello {}", &[&layer_name(layer)]);
            return;
        }
        self.checkpoint_now();
        let sel = self.selection.clone();
        let mut touched: Vec<usize> = self.doc.shapes.iter().filter(|s| sel.contains(&s.id)).map(|s| s.layer).collect();
        for s in self.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
            s.layer = layer;
        }
        touched.push(layer);
        touched.sort_unstable();
        touched.dedup();
        for l in touched {
            self.doc.lock_cut_mode(l);
        }
        self.doc.touch_layer(layer);
        self.current_layer = layer;
        self.selected_row = self.doc.shapes.iter().rev().find(|s| sel.contains(&s.id)).map(|s| self.doc.row_of(s)).or(Some(layer));
    }

    pub fn make_text_shape(&mut self, at: P2) -> u64 {
        // a new text starts straight, even if the last text picked followed a path
        self.text_style.path = None;
        self.text_style.path_offset = 0.0;
        let outline = crate::text::styled_outline(&crate::text::shown_text(&self.new_text, &self.text_style), self.text_size, &self.text_font, &self.text_style);
        let s = Shape::new(
            0,
            Geometry::Text { text: self.new_text.clone(), size: self.text_size, font: self.text_font.clone(), outline, style: self.text_style.clone() },
            self.current_layer,
            at[0],
            at[1],
        );
        self.checkpoint_now();
        self.doc.add_shape(s)
    }

    /// Change the language (None = follow the system), remember it and rebuild the system menu.
    /// Keep the settings from the Impostazioni window and act on the ones RayEtch uses.
    pub fn apply_prefs(&mut self, new: crate::prefs::Prefs, ctx: &egui::Context) {
        use crate::prefs::AppTheme;
        let old = std::mem::replace(&mut self.prefs, new);
        let p = &mut self.prefs;
        // theme: "Usa sfondo scuro" and "Tema dell'applicazione" both pick light or dark
        let mut light = None;
        if p.dark_background != old.dark_background {
            light = Some(!p.dark_background);
            p.theme = if p.dark_background { AppTheme::Dark } else { AppTheme::Light };
        } else if p.theme != old.theme {
            light = match p.theme {
                AppTheme::Light => Some(true),
                AppTheme::Dark => Some(false),
                AppTheme::System => ctx.system_theme().map(|t| t == egui::Theme::Light),
            };
        }
        if let Some(l) = light {
            if l != crate::theme::p().light {
                crate::theme::set_light(ctx, l);
                crate::theme::save_light(l);
            }
            p.dark_background = !l;
        }
        // text defaults for the next text
        if p.default_font != old.default_font || p.default_text_height != old.default_text_height {
            self.apply_text_defaults();
        }
        crate::prefs::set_current(&self.prefs);
        self.apply_display_prefs(ctx);
        self.prefs.save();
    }

    /// "Carattere predefinito" and "Altezza predefinita" for new text.
    pub fn apply_text_defaults(&mut self) {
        if crate::text::fonts().iter().any(|f| f.name == self.prefs.default_font) {
            self.text_font = self.prefs.default_font.clone();
        }
        self.text_size = self.prefs.default_text_height;
    }

    /// The Schermo settings that change how egui draws: antialiasing, reduced motion and the
    /// interface's text size.
    pub fn apply_display_prefs(&mut self, ctx: &egui::Context) {
        let p = &self.prefs;
        // "Abilita antialiasing": soft edges on lines and shapes
        ctx.tessellation_options_mut(|o| o.feathering = p.antialiasing);
        // the text sizes egui started with, so the font size setting scales from them each time
        static BASE: std::sync::OnceLock<Vec<(egui::TextStyle, f32)>> = std::sync::OnceLock::new();
        let base = BASE.get_or_init(|| ctx.global_style().text_styles.iter().map(|(k, f)| (k.clone(), f.size)).collect());
        let scale = FONT_SCALES[(p.font_size as usize).min(FONT_SCALES.len() - 1)];
        let reduce = p.reduce_motion;
        ctx.all_styles_mut(|st| {
            // "Riduci il movimento": no fades and slides
            st.animation_time = if reduce { 0.0 } else { DEFAULT_ANIMATION_S };
            // "Dimensione del font"
            for (k, size) in base {
                // window titles are egui's Heading: 18 by default made every title bar tall
                // next to the rest of the interface (the person, 25 December 2026)
                let size = if *k == egui::TextStyle::Heading { WINDOW_TITLE_SIZE } else { *size };
                if let Some(f) = st.text_styles.get_mut(k) {
                    f.size = size * scale;
                }
            }
        });
    }

    /// "Stato predefinito Taglia selezionato / Usa origine selezione" at start and on a new project.
    pub fn apply_job_defaults(&mut self) {
        self.job_opts.selected_only = self.prefs.default_cut_selected;
        self.job_opts.selection_origin = self.prefs.default_use_selection_origin;
    }

    /// "Carica le impostazioni di livello predefinite su nuovo o riavvia": the layers a new
    /// project starts with take the settings saved with "Rendi predefinito".
    pub fn apply_layer_defaults(&mut self) {
        if !self.prefs.load_default_layer_settings {
            return;
        }
        for (&i, d) in &self.cut_defaults {
            if let Some(l) = self.doc.layers.get_mut(i) {
                let name = l.name.clone();
                *l = d.clone();
                l.name = name;
            }
        }
    }

    /// Keep the Laser panel's states in the project, as far as the settings ask.
    pub fn store_job_state(&mut self) {
        let p = &self.prefs;
        let keep_sel = p.save_cut_selected_in_project;
        let keep_origin = p.save_job_origin_in_project;
        self.doc.job_state = crate::model::SavedJobState {
            cut_selected: keep_sel.then_some(self.job_opts.selected_only),
            selection_origin: keep_sel.then_some(self.job_opts.selection_origin),
            start_from: keep_origin.then_some(self.job_opts.start_from),
            job_origin: keep_origin.then_some(self.job_opts.job_origin),
        };
    }

    /// Bring back the Laser panel's states a project was saved with.
    fn restore_job_state(&mut self) {
        let j = self.doc.job_state.clone();
        if let Some(v) = j.cut_selected {
            self.job_opts.selected_only = v;
        }
        if let Some(v) = j.selection_origin {
            self.job_opts.selection_origin = v;
        }
        if let Some(v) = j.start_from {
            self.job_opts.start_from = v;
        }
        if let Some(v) = j.job_origin {
            self.job_opts.job_origin = v;
        }
    }

    /// "Esegui controlli delle dimensioni dello schermo all'avvio": once, early on, a screen too
    /// small for the main window gets a word in the status bar.
    fn screen_size_check(&mut self, ctx: &egui::Context) {
        if self.screen_checked || self.screenshot.is_some() {
            return;
        }
        let Some(m) = ctx.input(|i| i.viewport().monitor_size) else { return };
        self.screen_checked = true;
        if self.prefs.screen_size_checks && (m.x < MIN_SCREEN[0] || m.y < MIN_SCREEN[1]) {
            self.status = trf("Lo schermo è piccolo ({} × {}): alcuni pannelli potrebbero non entrare. Prova a ridurre la dimensione del font o delle icone nelle Impostazioni.", &[&format!("{:.0}", m.x), &format!("{:.0}", m.y)]);
        }
    }

    /// "Intervallo di salvataggio automatico": every so many minutes, when there are unsaved
    /// changes, a safety copy of the project goes to autosave.rayetch in the settings folder.
    fn autosave(&mut self, ctx: &egui::Context) {
        let mins = self.prefs.autosave_minutes;
        if mins == 0 || self.screenshot.is_some() {
            return;
        }
        let now = ctx.input(|i| i.time);
        if now - self.last_autosave < mins as f64 * 60.0 {
            return;
        }
        self.last_autosave = now;
        if self.dirty {
            crate::i18n::save_json("autosave.rayetch", &self.doc);
        }
    }

    pub fn set_language(&mut self, choice: Option<crate::i18n::Lang>, ctx: &egui::Context) {
        crate::i18n::save_choice(choice);
        crate::i18n::set(choice.unwrap_or_else(crate::i18n::system_lang));
        if self.system_menu.is_some() {
            // build the new menu first so the old one is only dropped once replaced
            let new_menu = crate::sysmenu::install(ctx);
            self.system_menu = new_menu;
        }
        self.title_cache.clear();
        self.status = tr("Pronto").into();
        ctx.request_repaint();
    }

    pub fn update_title(&mut self, ctx: &egui::Context) {
        // MainWindow::UpdateTitle (0x1006874fc): file name without extension (or "<untitled>"),
        // " *" when changed (0x102204bc9), " - " device name when there is one, " - " program name.
        // The window has no title bar now, but the title still names it in the taskbar and Dock.
        let name = self.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| tr("<senza titolo>").into());
        let mut t = format!("{}{}", name, if self.dirty { " *" } else { "" });
        // the running original shows "No Machine" here when no device is set (measured, MECHANICS.md round 65)
        t.push_str(" - ");
        t.push_str(if self.doc.device.name.is_empty() { tr("Nessuna macchina") } else { &self.doc.device.name });
        // "Nome Laser 1" (device settings), when given
        if !self.doc.device.laser1_name.trim().is_empty() {
            t.push_str(&format!(" ({})", self.doc.device.laser1_name.trim()));
        }
        t.push_str(" - RayEtch");
        // MainWindow::UpdateTitle adds "Beginner Mode" (0x102204bd2)
        if self.prefs.beginner_mode {
            t.push_str(&format!(" ({})", tr("Modalità principiante")));
        }
        if t != self.title_cache {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone()));
            self.title_cache = t;
        }
    }

    pub fn handle_screenshot(&mut self, ctx: &egui::Context) {
        // RAYETCH_OPEN=ungroupall (for testing): at frame 40 the imported drawing, all selected, is
        // ungrouped (⌘U), then one piece is selected
        if self.screenshot.as_ref().is_some_and(|ss| ss.frames == 40) && std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("ungroupall")) {
            self.selection = self.doc.shapes.iter().map(|s| s.id).collect();
            self.ungroup();
            let grouped = self.doc.shapes.iter().filter(|s| !s.groups.is_empty()).count();
            eprintln!("ungroupall: {} shapes, {grouped} still grouped", self.doc.shapes.len());
            if let Some(s) = self.doc.shapes.get(self.doc.shapes.len() / 2) {
                self.selection = vec![s.id];
            }
        }
        // RAYETCH_OPEN=trace (for testing): at frame 40 the Traccia immagine window opens on the
        // first picture
        if self.screenshot.as_ref().is_some_and(|ss| ss.frames == 40) && std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("trace")) {
            if let Some(id) = self.doc.shapes.iter().find(|s| matches!(s.geom, Geometry::Image { .. })).map(|s| s.id) {
                self.selection = vec![id];
                self.open_trace();
            }
        }
        // RAYETCH_OPEN=breakall (for testing): at frame 40 the imported drawing, all selected, is
        // broken apart; prints how many shapes there are and how many are still in a group
        if self.screenshot.as_ref().is_some_and(|ss| ss.frames == 40) && std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("breakall")) {
            let before = self.doc.shapes.len();
            self.selection = self.doc.shapes.iter().map(|s| s.id).collect();
            self.break_apart();
            let grouped = self.doc.shapes.iter().filter(|s| !s.groups.is_empty()).count();
            eprintln!("breakall: {before} shapes -> {} shapes, {grouped} still grouped", self.doc.shapes.len());
            // a click on one piece then picks just that piece
            self.selection.truncate(1);
        }
        let Some(ss) = self.screenshot.as_mut() else { return };
        ss.frames += 1;
        ctx.request_repaint();
        // RAYETCH_OPEN=editor,fill,switch (for testing): halfway, the layer goes back to Line,
        // to see that the editor keeps the size it had with the Fill options
        if ss.frames == 60 && std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("switch")) {
            self.doc.layers[0].mode = CutMode::Line;
        }
        // RAYETCH_OPEN=editor,cycle (for measuring): every 10 frames the editor shows another mode and
        // tab, with tabs on, so each state's size is seen; RAYETCH_DUMP_SIZES prints the sizes at the end
        if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("cycle")) && ss.frames % 10 == 0 && ss.frames < 100 {
            let k = (ss.frames / 10) as usize;
            let modes = [CutMode::Line, CutMode::Fill, CutMode::OffsetFill, CutMode::Image];
            self.doc.layers[0].mode = modes[k % 4];
            self.editor_tab = ((k / 4) % 2) as u8;
            self.doc.layers[0].tabs_enabled = true;
            self.doc.layers[0].manual_tabs = k % 2 == 1;
        }
        // RAYETCH_OPEN=editor,image,imgmodes (for measuring): every 9 frames the Image editor shows
        // another image mode (all twelve, 3D Slice on one pass to show its warning), so each text's size is seen
        if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("imgmodes")) && ss.frames % 9 == 0 && ss.frames < 108 {
            let k = (ss.frames / 9) as usize;
            let cs = &mut self.doc.layers[0];
            cs.image_mode = ImageMode::ALL[k % ImageMode::ALL.len()];
            cs.passes = 1;
        }
        // RAYETCH_OPEN=material,cycle: the test generator opens each of its three inline editors in turn
        if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("material") && v.contains("cycle")) && ss.frames % 20 == 0 && ss.frames < 100 {
            let e = (ss.frames / 20) as usize;
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("mt_editing"), if e <= 3 { Some(e - 1) } else { None::<usize> }));
        }
        if ss.frames == 118 && std::env::var_os("RAYETCH_DUMP_SIZES").is_some() {
            println!("{}", crate::theme::dump_sizes());
        }
        // RAYETCH_SHOT_AT=200 (tests): take the picture later, for longer RAYETCH_CLICKS scripts
        let shot_at = std::env::var("RAYETCH_SHOT_AT").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(120);
        if ss.frames >= shot_at && !ss.requested {
            ss.requested = true;
            let slot = ss.image.clone();
            ctx.request_screenshot(move |img| {
                *slot.lock().unwrap() = Some(img);
            });
        }
        let got = ss.image.lock().unwrap().take();
        if let Some(img) = got {
            let [w, h] = img.size;
            let mut buf = Vec::with_capacity(w * h * 4);
            for p in &img.pixels {
                buf.extend_from_slice(&p.to_array());
            }
            if let Some(dir) = ss.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            // Windows often hands back the window's see-through alpha (the same dark
            // sheet a modal dialog paints). The colours are already the real ones:
            // keep them and store a solid picture.
            for px in buf.chunks_exact_mut(4) {
                px[3] = 255;
            }
            match image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                Some(im) => {
                    if let Err(e) = im.save(&ss.path) {
                        eprintln!("screenshot save failed: {e}");
                    }
                }
                None => eprintln!("screenshot buffer invalid"),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ss.frames > 600 {
            eprintln!("screenshot timed out");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Mouse input played back for testing: RAYETCH_CLICKS="frame:click:x,y;frame:drag:x1,y1,x2,y2"
/// (window points). Each step becomes the pointer events a person's hand would make.
pub fn scripted_input() -> Vec<(u32, egui::Event)> {
    let Ok(script) = std::env::var("RAYETCH_CLICKS") else { return Vec::new() };
    let mut out = Vec::new();
    let mv = |x: f32, y: f32| egui::Event::PointerMoved(egui::pos2(x, y));
    let btn = |x: f32, y: f32, pressed: bool| egui::Event::PointerButton { pos: egui::pos2(x, y), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for step in script.split(';').filter(|s| !s.trim().is_empty()) {
        let parts: Vec<&str> = step.trim().split(':').collect();
        let (Some(f), Some(kind), Some(nums)) = (parts.first().and_then(|f| f.parse::<u32>().ok()), parts.get(1), parts.get(2)) else { continue };
        // "frame:type:text" types text; "frame:key:Enter" (or Backspace, Escape, A…) presses a key
        if *kind == "type" {
            out.push((f, egui::Event::Text(nums.to_string())));
            continue;
        }
        if *kind == "key" {
            // "cmd+A" holds Cmd (Ctrl on Windows and Linux)
            let (modifiers, name) = match nums.strip_prefix("cmd+") {
                Some(rest) => (egui::Modifiers::COMMAND, rest),
                None => (egui::Modifiers::default(), *nums),
            };
            if let Some(k) = egui::Key::from_name(name) {
                for (d, pressed) in [(0, true), (1, false)] {
                    out.push((f + d, egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers }));
                }
            }
            continue;
        }
        let n: Vec<f32> = nums.split(',').filter_map(|v| v.trim().parse().ok()).collect();
        match (*kind, n.as_slice()) {
            ("click", [x, y]) => {
                out.push((f, mv(*x, *y)));
                out.push((f + 2, btn(*x, *y, true)));
                out.push((f + 4, btn(*x, *y, false)));
            }
            // the pointer moved there and left (a hover)
            ("move", [x, y]) => out.push((f, mv(*x, *y))),
            ("rclick", [x, y]) => {
                let rb = |pressed: bool| egui::Event::PointerButton { pos: egui::pos2(*x, *y), button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() };
                out.push((f, mv(*x, *y)));
                out.push((f + 2, rb(true)));
                out.push((f + 4, rb(false)));
            }
            ("dclick", [x, y]) => {
                out.push((f, mv(*x, *y)));
                out.push((f + 2, btn(*x, *y, true)));
                out.push((f + 3, btn(*x, *y, false)));
                out.push((f + 4, btn(*x, *y, true)));
                out.push((f + 5, btn(*x, *y, false)));
            }
            ("hold", [x, y]) => {
                out.push((f, mv(*x, *y)));
                out.push((f + 2, btn(*x, *y, true)));
                out.push((f + 45, btn(*x, *y, false)));
            }
            ("drag", [x1, y1, x2, y2]) => {
                out.push((f, mv(*x1, *y1)));
                out.push((f + 2, btn(*x1, *y1, true)));
                for k in 1..=10 {
                    let t = k as f32 / 10.0;
                    out.push((f + 2 + k, mv(x1 + (x2 - x1) * t, y1 + (y2 - y1) * t)));
                }
                out.push((f + 14, btn(*x2, *y2, false)));
            }
            _ => {}
        }
    }
    out
}

impl eframe::App for RayEtch {
    /// eframe's own background is a near-black colour that is partly see-through
    /// (alpha 180), the same dark sheet a modal dialog lays over a window. On
    /// Windows that sheet stays in the picture and hides the workspace. This
    /// window is solid, so the background is solid too.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        crate::theme::p().bg.to_opaque().to_normalized_gamma_f32()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(p) = self.relaunch_on_exit.take() {
            crate::update::relaunch(&p);
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // RAYETCH_SHIFT=1 (for testing): Shift counts as held the whole run
        if std::env::var_os("RAYETCH_SHIFT").is_some() {
            raw_input.events.push(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
        }
        if self.input_script.is_empty() {
            return;
        }
        self.input_frame += 1;
        let f = self.input_frame;
        raw_input.events.extend(self.input_script.iter().filter(|(at, _)| *at == f).map(|(_, e)| e.clone()));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // Windows 11 paints its own dark acrylic (the material behind a modal
        // dialog) over a borderless window. Turn that sheet off.
        #[cfg(windows)]
        disable_windows_backdrop(frame);
        #[cfg(not(windows))]
        let _ = frame;
        let ctx = ui.ctx().clone();
        // A solid coat under everything, so no translucent gap can dim the window.
        ui.painter().rect_filled(ui.max_rect(), 0.0, crate::theme::p().bg.to_opaque());
        self.poll_laser();
        self.sync_path_texts();
        self.poll_import(&ctx);
        self.auto_connect(&ctx);
        if !crate::system_frame() {
            crate::panels::window_resize_edges(&ctx);
        }
        crate::vartext::sync(&self.doc.vars);
        // the recent projects changed: the macOS menu bar shows the new list
        if std::mem::take(&mut self.menu_dirty) && self.system_menu.is_some() {
            let new_menu = crate::sysmenu::install(&ctx);
            self.system_menu = new_menu;
        }
        self.auto_update_check(&ctx);
        crate::sysmenu::handle(self, &ctx);
        self.handle_shortcuts(&ctx);
        self.update_title(&ctx);
        if self.system_menu.is_none() {
            crate::panels::menu_bar(self, ui);
        }
        crate::panels::main_toolbar(self, ui);
        crate::panels::numeric_bar(self, ui);
        crate::panels::status_bar(self, ui);
        crate::panels::palette_bar(self, ui);
        crate::panels::tool_bar(self, ui);
        crate::artlib::panel(self, ui);
        // Modifica nodi: its toolbar beside the tools (pictures 24-32)
        crate::curves::node_toolbar(self, ui);
        crate::panels::right_panel(self, ui);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(crate::theme::p().canvas_out)).show(ui, |ui| {
            crate::canvas::canvas(self, ui);
        });
        crate::panels::windows(self, &ctx);
        crate::measure::window(self, &ctx);
        crate::lasertest_ui::windows(self, &ctx);
        self.save_prompt(&ctx);
        // Shift held while RayEtch opens resets the layout, as the original
        if !self.start_shift_checked {
            let (t, shift) = ctx.input(|i| (i.time, i.modifiers.shift));
            if shift && self.screenshot.is_none() {
                self.reset_layout = true;
                self.status = tr("Maiusc all'avvio: layout predefinito ripristinato.").into();
                self.start_shift_checked = true;
            } else if t > START_SHIFT_S {
                self.start_shift_checked = true;
            }
        }
        // dropped files
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        for p in dropped {
            if crate::fileicon::is_project(&p) {
                self.open_path(p, &ctx);
            } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case(crate::bundles::EXT)) {
                self.open_bundle(&p);
            } else {
                self.import_path(&p);
            }
        }
        self.autosave(&ctx);
        // the job clock: stopped while paused, gone when the job is; the times tick each second
        if self.job_progress.is_none() {
            self.job_timer = None;
        } else if let Some(t) = self.job_timer.as_mut() {
            t.set_paused(self.paused);
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.screen_size_check(&ctx);
        start_maximized(&ctx, self.screenshot.is_some());
        crate::panels::SPEED_MM_S.store(self.doc.device.speed_mm_s, std::sync::atomic::Ordering::Relaxed);
        if let Some(t) = self.clip_out.take() {
            ctx.copy_text(t);
        }
        self.window_focused = ctx.input(|i| i.viewport().focused.unwrap_or(true) && !i.viewport().minimized.unwrap_or(false));
        self.handle_screenshot(&ctx);
        // the laser's events wake the window themselves; this only keeps an eye on it
        if self.connected.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(1000));
        }
        // the Ruida / Galvo threads don't wake it: look for their answer
        if self.device_job.is_some() || self.live_frame.as_ref().is_some_and(|l| l.stop.is_some()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

impl RayEtch {
    /// Once a day, 2 s after start, look for a newer version quietly (MainWindow::runUpdateCheck
    /// 0x10068122c). Off in --screenshot runs and when the person turned it off in Updates.
    fn auto_update_check(&mut self, ctx: &egui::Context) {
        if !self.auto_update_pending {
            return;
        }
        if ctx.input(|i| i.time) < crate::update::AUTO_CHECK_DELAY_S {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            return;
        }
        self.auto_update_pending = false;
        crate::i18n::save_json("update_check_day.json", &crate::update::today());
        self.updates.start(ctx, true);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        // while a true nest searches the design isn't edited (its window has the buttons)
        if self.nest_job.is_some() {
            return;
        }
        // while the hotkey editor waits for a key, the keys are its own
        if crate::hotkeys::editing() {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        // asked with RayEtch's own key, answered with the person's (Modifica tasti di scelta rapida)
        let sc = |m: Modifiers, k: Key| match crate::hotkeys::remap(m, k) {
            Some((m, k)) => ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k))),
            None => false,
        };
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        // With the system menu these keys belong to its items (File, Anteprima).
        let menu_keys = self.system_menu.is_none();
        if menu_keys && sc(cmd, Key::N) {
            self.new_doc(ctx);
        }
        if menu_keys && sc(cmd, Key::O) {
            self.open_dialog(ctx);
        }
        if menu_keys && sc(cmd_shift, Key::S) {
            self.save(true);
        }
        if menu_keys && sc(cmd, Key::S) {
            self.save(false);
        }
        if menu_keys && sc(cmd, Key::I) {
            self.import_dialog();
        }
        // the File menu's other keys (reference pictures 26-27)
        if menu_keys && sc(Modifiers::ALT | cmd, Key::N) {
            self.show_notes = true;
        }
        if menu_keys && sc(Modifiers::ALT, Key::X) {
            self.export_drawing();
        }
        if menu_keys && sc(cmd_shift, Key::P) {
            self.print(true);
        }
        if menu_keys && sc(cmd, Key::P) {
            self.print(false);
        }
        if menu_keys && sc(Modifiers::ALT, Key::P) {
            self.open_preview();
        }
        // the Finestra menu's keys (reference picture 41)
        if menu_keys && sc(cmd_shift, Key::A) {
            crate::windowmenu::zoom_to_selection(self);
        }
        if menu_keys && sc(cmd, Key::Num0) {
            self.view.fit_pending = true;
        }
        if menu_keys && (sc(cmd, Key::Plus) || sc(cmd, Key::Equals)) {
            crate::canvas::zoom_relative(self, crate::canvas::ZOOM_IN_FACTOR);
        }
        if menu_keys && sc(cmd, Key::Minus) {
            crate::canvas::zoom_relative(self, crate::canvas::ZOOM_OUT_FACTOR);
        }
        if menu_keys && sc(Modifiers::ALT | Modifiers::SHIFT, Key::W) {
            crate::windowmenu::run(self, ctx, "toggle_fill");
        }
        if menu_keys && sc(Modifiers::NONE, Key::F12) {
            crate::windowmenu::run(self, ctx, "toggle_docks");
        }
        if typing {
            return;
        }
        // ⌘K / Ctrl+K: Ritaglia (the scissors' shortcut in the original's tooltip)
        if sc(cmd, Key::K) {
            self.tool = Tool::Trim;
        }
        // the Organizza menu's keys (reference pictures 29-31)
        if sc(cmd_shift, Key::H) {
            self.mirror(true);
        }
        if sc(cmd_shift, Key::V) {
            self.mirror(false);
        }
        if sc(cmd_shift, Key::M) {
            self.mirror_across_line();
        }
        if sc(cmd_shift, Key::N) && !self.selection.is_empty() {
            self.open_nest_dialog();
        }
        if sc(cmd, Key::U) {
            self.ungroup();
        }
        if sc(cmd, Key::Num2) {
            self.start_two_point();
        }
        if sc(Modifiers::ALT, Key::B) {
            self.break_apart();
        }
        if sc(cmd, Key::ArrowUp) {
            self.reorder(2);
        }
        if sc(cmd, Key::ArrowDown) {
            self.reorder(3);
        }
        if sc(Modifiers::NONE, Key::Period) {
            self.rotate_sel(-90.0);
        }
        if sc(Modifiers::NONE, Key::Comma) {
            self.rotate_sel(90.0);
        }
        // the Strumenti laser menu's keys (reference picture 32)
        for (k, id) in [(Key::Num0, "pnc_wizard"), (Key::Num1, "pnc_first"), (Key::Num2, "pnc_second"), (Key::Num3, "pnc_align"), (Key::Num4, "pnc_align_noscale")] {
            if sc(Modifiers::ALT, k) && self.can(id) {
                crate::sysmenu::run(self, ctx, id);
            }
        }
        if sc(cmd_shift, Key::R) {
            crate::sysmenu::run(self, ctx, "rotary");
        }
        if sc(Modifiers::ALT | Modifiers::SHIFT, Key::D) {
            self.open_devices();
        }
        // the Strumenti menu's keys (reference picture 28)
        let (alt, alt_shift) = (Modifiers::ALT, Modifiers::ALT | Modifiers::SHIFT);
        if sc(alt_shift, Key::C) {
            self.cut_shapes();
        }
        if sc(alt_shift, Key::Num8) {
            self.combine_selection(crate::combine::CombineOp::Intersect);
        }
        if sc(cmd, Key::L) {
            self.tool = Tool::Line;
        }
        if sc(cmd, Key::R) {
            self.tool = Tool::Rect;
            self.shape_tool = Tool::Rect;
        }
        if sc(cmd, Key::E) {
            self.tool = Tool::Ellipse;
            self.shape_tool = Tool::Ellipse;
        }
        if sc(cmd, Key::T) {
            self.tool = Tool::Text;
        }
        if sc(cmd, Key::W) {
            self.weld();
        }
        if sc(cmd, Key::B) {
            self.open_combine_assistant();
        }
        if sc(cmd, Key::Tab) {
            self.tool = Tool::Tabs;
        }
        if sc(alt, Key::M) {
            self.tool = Tool::Measure;
        }
        if sc(alt, Key::O) {
            self.open_offset();
        }
        if sc(alt, Key::Plus) || sc(alt, Key::Equals) {
            self.combine_selection(crate::combine::CombineOp::Union);
        }
        if sc(alt, Key::Minus) {
            self.combine_selection(crate::combine::CombineOp::Subtract);
        }
        if sc(alt, Key::I) {
            self.open_adjust();
        }
        if sc(alt, Key::T) {
            self.open_trace();
        }
        if ctx.input(|i| i.modifiers.command && i.events.iter().any(|e| matches!(e, egui::Event::Text(t) if t == "<"))) {
            self.tool = Tool::Nodes;
        }
        // the Modifica menu's keys (reference picture 25); with Shift before the plain ones
        let alt = Modifiers::ALT;
        let alt_shift = Modifiers::ALT | Modifiers::SHIFT;
        if sc(cmd_shift, Key::I) {
            self.invert_selection();
        }
        if sc(cmd_shift, Key::C) {
            self.convert_to_path();
        }
        if sc(cmd_shift, Key::B) {
            self.convert_to_bitmap();
        }
        if sc(alt_shift, Key::O) && !self.selection.is_empty() {
            self.open_optimize();
        }
        if sc(alt, Key::J) {
            self.auto_join();
        }
        if sc(alt, Key::D) {
            self.delete_duplicates();
        }
        if sc(alt, Key::V) {
            self.paste_in_place();
        }
        if sc(cmd_shift, Key::Z) || sc(cmd, Key::Y) {
            self.do_redo();
        }
        if sc(cmd, Key::Z) {
            self.do_undo();
        }
        if sc(cmd, Key::C) {
            self.copy();
        }
        if sc(cmd, Key::X) {
            self.cut();
        }
        // "Usa appunti di sistema": shapes copied in any RayEtch window come in from the system
        // clipboard (a paste brings its text as an event)
        let from_system: Option<Vec<Shape>> = if self.prefs.use_system_clipboard {
            ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(t) => t.strip_prefix(CLIP_MARK).or_else(|| t.strip_prefix(OLD_CLIP_MARK)).and_then(|j| serde_json::from_str(j).ok()),
                    _ => None,
                })
            })
        } else {
            None
        };
        let paste_key = sc(cmd, Key::V);
        if let Some(shapes) = from_system {
            self.clipboard = shapes;
            self.paste(5.0);
        } else if paste_key {
            self.paste(5.0);
        }
        if sc(cmd, Key::D) {
            self.duplicate();
        }
        if sc(cmd, Key::A) {
            self.select_all();
        }
        // ⌘G / ⇧⌘G: on macOS the system menu owns these keys
        if menu_keys && sc(cmd_shift, Key::G) {
            self.ungroup();
        }
        if menu_keys && sc(cmd, Key::G) {
            self.group();
        }
        let (del, esc, enter) = ctx.input(|i| (i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace), i.key_pressed(Key::Escape), i.key_pressed(Key::Enter)));
        if del && self.tool == Tool::Nodes {
            self.delete_picked_node();
        } else if del {
            self.delete_selection();
        }
        if enter && self.warp.is_some() {
            self.finish_warp(true);
        }
        if esc && self.tool == Tool::TwoPoint && self.two_point.reference.is_some() {
            // put the shapes back as they were before the two-point turn
            for o in std::mem::take(&mut self.two_point.orig) {
                if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == o.id) {
                    *s = o;
                }
            }
            self.undo.pop();
        }
        if esc && self.warp.is_some() {
            self.finish_warp(false);
        } else if esc {
            self.two_point = Default::default();
            self.tangent.lines.clear();
            self.node_edit = Default::default();
            if self.line_pts.len() > 1 {
                // Esc ends a line being drawn and keeps it, open, as drawn so far (the person,
                // 12 December 2026: it used to be thrown away); a lone first point goes
                crate::canvas::finish_line(self, false);
            } else if !self.line_pts.is_empty() {
                self.line_pts.clear();
            } else if self.tool != Tool::Select {
                // Esc ends a tool; for the ruler it also closes Misurazione (MeasureTool::Escape)
                self.measure = crate::measure::MeasureState { inches: self.measure.inches, ..Default::default() };
                self.tool = Tool::Select;
            } else {
                self.selection.clear();
            }
        }
        if enter && self.line_pts.len() > 1 {
            crate::canvas::finish_line(self, false);
        }
        // arrow moves: Impostazioni > Unità e Griglie > Incrementi spostamento forma
        let (shift, cmd) = ctx.input(|i| (i.modifiers.shift, i.modifiers.command));
        // as the original: plain 1 mm, ⌘ 5 mm, ⇧ 20 mm, ⇧⌘ a tenth of the plain step
        let step = match (shift, cmd) {
            (true, true) => self.prefs.nudge / 10.0,
            (true, false) => self.prefs.nudge_coarse,
            (false, true) => self.prefs.nudge_fine,
            _ => self.prefs.nudge,
        };
        let mut d = [0.0, 0.0];
        ctx.input(|i| {
            if i.key_pressed(Key::ArrowLeft) {
                d[0] -= step;
            }
            if i.key_pressed(Key::ArrowRight) {
                d[0] += step;
            }
            if i.key_pressed(Key::ArrowUp) {
                d[1] += step;
            }
            if i.key_pressed(Key::ArrowDown) {
                d[1] -= step;
            }
        });
        if d != [0.0, 0.0] && !self.selection.is_empty() {
            self.transform_selection(|s, _| {
                s.tx += d[0];
                s.ty += d[1];
            });
        }
        let single = |k: Key| ctx.input(|i| i.key_pressed(k) && i.modifiers.is_none());
        if single(Key::Plus) || single(Key::Equals) {
            crate::canvas::zoom_relative(self, crate::canvas::ZOOM_IN_FACTOR);
        }
        if single(Key::Minus) {
            crate::canvas::zoom_relative(self, crate::canvas::ZOOM_OUT_FACTOR);
        }
    }

    pub fn open_preview(&mut self) {
        crate::barcode::refresh_variable(self);
        let (job, _) = self.job_gcode();
        self.preview = Some(Preview::new(job, None, &self.doc));
    }
}

/// How long after start a held Shift still resets the layout (s; *estimated*).
const START_SHIFT_S: f64 = 1.5;

/// The clock of a running job, for the times under the laser buttons.
pub struct JobTimer {
    pub start: Instant,
    /// estimated length from the preview's motion model, seconds
    pub estimate: f64,
    pub paused_at: Option<Instant>,
    pub paused_total: Duration,
    /// share of the job's time done once `i` lines are sent (len = lines + 1); empty = by lines
    cum: Vec<f64>,
    /// the last time shown and when, so the countdown runs smoothly
    shown: std::cell::Cell<Option<(f64, f64)>>,
}

impl JobTimer {
    /// `line_secs`: each sent line's own time (gcode::line_seconds), to weigh the progress.
    /// With no estimate (a G-code file) their sum is the estimate.
    pub fn new(estimate: f64, line_secs: &[f64]) -> Self {
        let sum: f64 = line_secs.iter().sum();
        let mut cum = Vec::new();
        if sum > 0.0 {
            cum.reserve(line_secs.len() + 1);
            let mut acc = 0.0;
            cum.push(0.0);
            for t in line_secs {
                acc += t;
                cum.push(acc / sum);
            }
        }
        let estimate = if estimate > 0.0 { estimate } else { sum };
        JobTimer { start: Instant::now(), estimate, paused_at: None, paused_total: Duration::ZERO, cum, shown: std::cell::Cell::new(None) }
    }

    /// Seconds the job has been running, pauses left out.
    pub fn elapsed(&self) -> f64 {
        let now = self.paused_at.unwrap_or_else(Instant::now);
        now.saturating_duration_since(self.start).saturating_sub(self.paused_total).as_secs_f64()
    }

    /// Share of the job's time done when `sent` of `total` lines have gone (0..1). Lines are
    /// weighed by their own time; a `$X` put in front by the connection shifts the count by one.
    pub fn time_done(&self, sent: usize, total: usize) -> f64 {
        if self.cum.len() >= 2 {
            let n = self.cum.len() - 1;
            let i = sent.saturating_sub(total.saturating_sub(n)).min(n);
            self.cum[i]
        } else {
            sent as f64 / total.max(1) as f64
        }
    }

    /// Seconds left, without smoothing: the estimate of the part still to do, corrected by how
    /// fast the machine has really gone so far (fully trusted from a tenth of the job).
    pub fn remaining_raw(&self, f: f64) -> Option<f64> {
        let f = f.clamp(0.0, 1.0);
        if self.estimate <= 0.0 {
            return None;
        }
        let left = self.estimate * (1.0 - f);
        let e = self.elapsed();
        let done_est = self.estimate * f;
        if f < 0.02 || e < 5.0 || done_est <= 0.0 {
            return Some((self.estimate - e).max(0.0));
        }
        // how fast the machine really goes against the estimate; trusted fully from a tenth of
        // the job (it was a quarter, and capped at 3× either way)
        let ratio = (e / done_est).clamp(0.2, 5.0);
        let w = (f / 0.1).min(1.0);
        Some(left * (1.0 + (ratio - 1.0) * w))
    }

    /// Seconds left as shown: it counts down a second each second and drifts gently toward the
    /// new figure, so it doesn't jump with each batch of lines the laser takes.
    pub fn remaining(&self, sent: usize, total: usize) -> Option<f64> {
        let target = self.remaining_raw(self.time_done(sent, total))?;
        let now = self.elapsed();
        let shown = match self.shown.get() {
            Some((prev, at)) => {
                let dt = (now - at).max(0.0);
                let ticking = (prev - dt).max(0.0);
                let k = (dt / 8.0).min(1.0);
                ticking + (target - ticking) * k
            }
            None => target,
        };
        self.shown.set(Some((shown, now)));
        Some(shown.max(0.0))
    }

    /// Keep the clock still while the job is paused.
    pub fn set_paused(&mut self, paused: bool) {
        match (paused, self.paused_at) {
            (true, None) => self.paused_at = Some(Instant::now()),
            (false, Some(t)) => {
                self.paused_total += t.elapsed();
                self.paused_at = None;
            }
            _ => {}
        }
    }
}

/// Open filling the screen on Linux and Windows too. The window has no system frame, and many
/// Linux window managers ignore "maximised" asked for before such a window first shows (the
/// person's Linux Mint opened it smaller). So once it is on screen it is asked again; if it
/// still isn't maximised a moment later, it is placed at the screen's top-left at the
/// screen's size. Only at start: later the person sizes it as they like.
fn start_maximized(ctx: &egui::Context, screenshot: bool) {
    if cfg!(target_os = "macos") || screenshot {
        return;
    }
    let id = egui::Id::unique("start_maximized_frame");
    let frame: u32 = ctx.data_mut(|d| {
        let f = d.get_temp_mut_or(id, 0u32);
        *f = f.saturating_add(1);
        *f
    });
    if frame > 60 {
        return;
    }
    let (maximized, fullscreen, monitor) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false), i.viewport().monitor_size));
    if maximized || fullscreen {
        ctx.data_mut(|d| d.insert_temp(id, 1000u32));
        return;
    }
    match frame {
        3 | 20 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true)),
        45 => {
            if let Some(m) = monitor {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(0.0, 0.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(m));
            }
        }
        _ => {}
    }
    ctx.request_repaint();
}

/// "h:mm:ss" or "m:ss".
pub fn clock_text(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Start of the text RayEtch puts on the system clipboard for copied shapes.
pub const CLIP_MARK: &str = "RAYETCH-SHAPES\n";
/// The same mark from before the program was renamed (BeamForge), still read on paste.
const OLD_CLIP_MARK: &str = "BEAMFORGE-SHAPES\n";

/// The system's error sound (Riproduci il suono dell'errore se l'invio del file fallisce).
fn error_sound() {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("afplay").arg("/System/Library/Sounds/Basso.aiff").spawn();
    } else if cfg!(windows) {
        let _ = std::process::Command::new("powershell").args(["-NoProfile", "-Command", "[System.Media.SystemSounds]::Hand.Play()"]).spawn();
    } else {
        let _ = std::process::Command::new("canberra-gtk-play").args(["-i", "dialog-error"]).spawn();
    }
}

/// Add one line to joblog.csv beside the settings: date and time (UTC), project, estimated
/// time and G-code lines (Salva registro lavori).
fn write_job_log(project: &str, secs: f64, lines: usize) {
    use std::io::Write;
    let Some(path) = crate::i18n::settings_file("joblog.csv") else { return };
    let new = !path.exists();
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    if new {
        let _ = writeln!(f, "data;progetto;tempo stimato (s);righe G-code");
    }
    let _ = writeln!(f, "{};{};{:.0};{}", utc_now(), project.replace(';', ","), secs, lines);
}

/// "AAAA-MM-GG hh:mm" in UTC, without a date library (days to civil date, H. Hinnant's method).
/// Windows 11 draws a dark acrylic sheet (the same material it puts behind a
/// modal dialog) across a window with no title bar. Ask it not to.
#[cfg(windows)]
fn disable_windows_backdrop(frame: &eframe::Frame) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Ordering::Relaxed) {
        return;
    }
    use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(window) = handle.as_raw() else { return };
    let hwnd = window.hwnd.get() as *mut std::ffi::c_void;

    #[repr(C)]
    struct BlurBehind {
        flags: u32,
        enable: i32,
        region: *mut std::ffi::c_void,
        transition: i32,
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: *mut std::ffi::c_void, attr: u32, value: *const std::ffi::c_void, size: u32) -> i32;
        fn DwmEnableBlurBehindWindow(hwnd: *mut std::ffi::c_void, blur: *const BlurBehind) -> i32;
    }

    unsafe {
        // DWMWA_SYSTEMBACKDROP_TYPE = 38, DWMSBT_NONE = 1
        let none: i32 = 1;
        DwmSetWindowAttribute(hwnd, 38, &none as *const i32 as *const std::ffi::c_void, 4);
        let blur = BlurBehind { flags: 0x1, enable: 0, region: std::ptr::null_mut(), transition: 0 };
        DwmEnableBlurBehindWindow(hwnd, &blur);
    }
    DONE.store(true, Ordering::Relaxed);
}

fn utc_now() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, (rem / 60) % 60)
}

#[cfg(test)]
mod job_timer_tests {
    use super::*;

    #[test]
    fn remaining_follows_time_and_pace() {
        // two lines: a 1 s step and a 9 s cut; after the first only a tenth of the time is done
        let t = JobTimer::new(10.0, &[1.0, 9.0]);
        assert!((t.time_done(1, 2) - 0.1).abs() < 1e-9);
        // a "$X" sent first shifts the count by one
        assert!((t.time_done(2, 3) - 0.1).abs() < 1e-9);
        // 5 minutes in, 40 % of the time done, estimated 12 minutes: the machine runs slower
        // than estimated (300 s for 288 s), so a bit more than the 432 s estimated is left
        let mut t = JobTimer::new(720.0, &[]);
        t.start = Instant::now() - Duration::from_secs(300);
        let r = t.remaining_raw(0.4).unwrap();
        assert!((r - 450.0).abs() < 2.0, "{r}");
        // at the start only the estimate speaks
        let fresh = JobTimer::new(600.0, &[]);
        assert!((fresh.remaining(0, 10).unwrap() - 600.0).abs() < 1.0);
        // G-code line times: 10 mm at F600 (10 mm/s) is 1 s, relative and inch modes followed
        let sim = crate::gcode::Sim { rapid: 100.0, ..Default::default() };
        let l: Vec<String> = ["G21", "G90", "G1X10F600", "G0X110", "G91", "G1Y10", "G4P2"].iter().map(|s| s.to_string()).collect();
        let s = crate::gcode::line_seconds(&l, &sim);
        assert_eq!(s.len(), 7);
        assert!((s[2] - 1.0).abs() < 1e-9 && (s[3] - 1.0).abs() < 1e-9 && (s[5] - 1.0).abs() < 1e-9 && (s[6] - 2.0).abs() < 1e-9, "{s:?}");
        assert_eq!(clock_text(3725.0), "1:02:05");
        assert_eq!(clock_text(65.0), "1:05");
    }
}
