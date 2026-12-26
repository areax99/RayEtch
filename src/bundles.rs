//! File › Pacchetti (the original's BundleExportDialog / BundleImportDialog, LightBurn 2.3 guide
//! "User Bundles"): one ZIP with the parts the person picks (settings, hotkeys, material test
//! presets, image presets, devices with their cameras, material libraries, art libraries) to move
//! RayEtch to another computer. Projects aren't included.
//!
//! On import each part found can be ticked; a part identical to what is here is greyed. Devices
//! whose name is already used by a different device come in as a copy ("Nome (2)"); a library
//! with the same file name but other contents comes in as a new copy. The rest replaces what is
//! here, after a copy of the current settings goes to backups/.
//! File › Preferenze › Carica preferenze di backup: the window with the dated copies.

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use eframe::egui::{self, RichText};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const EXT: &str = crate::filemenu::BUNDLE_EXT;
const MANIFEST: &str = "manifest.json";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Part {
    Settings,
    Hotkeys,
    TestPresets,
    ImagePresets,
    Devices,
    MaterialLibs,
    ArtLibs,
}

pub const PARTS: [Part; 7] = [Part::Settings, Part::Hotkeys, Part::TestPresets, Part::ImagePresets, Part::Devices, Part::MaterialLibs, Part::ArtLibs];

impl Part {
    pub fn label(self) -> &'static str {
        match self {
            Part::Settings => tr("Impostazioni di RayEtch"),
            Part::Hotkeys => tr("Tasti di scelta rapida"),
            Part::TestPresets => tr("Preset dei test materiale"),
            Part::ImagePresets => tr("Preset immagine"),
            Part::Devices => tr("Dispositivi (incluse le telecamere)"),
            Part::MaterialLibs => tr("Librerie dei materiali"),
            Part::ArtLibs => tr("Librerie artistiche"),
        }
    }
    fn folder(self) -> &'static str {
        match self {
            Part::Settings => "settings",
            Part::Hotkeys => "hotkeys",
            Part::TestPresets => "test_presets",
            Part::ImagePresets => "image_presets",
            Part::Devices => "devices",
            Part::MaterialLibs => "materials",
            Part::ArtLibs => "art",
        }
    }
    fn from_folder(f: &str) -> Option<Part> {
        PARTS.into_iter().find(|p| p.folder() == f)
    }
}

/// The settings folder's files of each part (libraries are found through their lists).
fn files_of(part: Part) -> &'static [&'static str] {
    match part {
        Part::Settings => &[
            "prefs.json", "settings.json", "update_auto.json", "arrange_prefs.json", "nest_prefs.json", "export_prefs.json",
            "renderer.json", "window_sizes.json", "panel_width.json", "user_web_tools.json", "last_barcode.json",
        ],
        Part::Hotkeys => &[crate::hotkeys::FILE],
        Part::TestPresets => &["material_test_presets.json", "interval_test.json"],
        Part::ImagePresets => &["image_presets.json"],
        Part::Devices => &["devices.json", "cameras.json", "macros.json"],
        Part::MaterialLibs | Part::ArtLibs => &[],
    }
}

fn settings_dir() -> Option<PathBuf> {
    crate::i18n::settings_file("prefs.json").and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

/// The library files the lists name (material_libraries.json, art_libraries.json).
fn library_paths(part: Part) -> Vec<PathBuf> {
    match part {
        Part::MaterialLibs => {
            #[derive(serde::Deserialize, Default)]
            #[serde(default)]
            struct L {
                paths: Vec<PathBuf>,
            }
            crate::i18n::load_json::<L>("material_libraries.json").unwrap_or_default().paths
        }
        Part::ArtLibs => crate::i18n::load_json::<Vec<PathBuf>>("art_libraries.json").unwrap_or_default(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|p| p.is_file())
    .collect()
}

/// (name in the bundle, file here) for one part. Theme files go with the settings.
fn local_files(part: Part) -> Vec<(String, PathBuf)> {
    let Some(dir) = settings_dir() else { return Vec::new() };
    let mut v: Vec<(String, PathBuf)> = files_of(part).iter().map(|f| (f.to_string(), dir.join(f))).filter(|(_, p)| p.is_file()).collect();
    if part == Part::Settings {
        if let Ok(rd) = std::fs::read_dir(dir.join("themes")) {
            for e in rd.flatten().filter(|e| e.path().is_file()) {
                v.push((format!("themes/{}", e.file_name().to_string_lossy()), e.path()));
            }
        }
    }
    for p in library_paths(part) {
        if let Some(n) = p.file_name() {
            v.push((n.to_string_lossy().into_owned(), p));
        }
    }
    v
}

/// Write a bundle with `parts`; returns how many files went in.
pub fn write_bundle(path: &Path, parts: &[Part]) -> Result<usize, String> {
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut n = 0;
    let mut names: Vec<&str> = Vec::new();
    for &part in parts {
        let files = local_files(part);
        if files.is_empty() {
            continue;
        }
        names.push(part.folder());
        for (name, p) in files {
            z.start_file(format!("{}/{name}", part.folder()), opts).map_err(|e| e.to_string())?;
            z.write_all(&std::fs::read(&p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            n += 1;
        }
    }
    z.start_file(MANIFEST, opts).map_err(|e| e.to_string())?;
    z.write_all(serde_json::json!({ "rayetch_bundle": 1, "parts": names }).to_string().as_bytes()).map_err(|e| e.to_string())?;
    z.finish().map_err(|e| e.to_string())?;
    Ok(n)
}

/// A bundle's files by part. Bundles from earlier RayEtch builds (the whole settings folder
/// flat) are sorted by file name.
pub fn read_bundle(path: &Path) -> Result<BTreeMap<Part, Vec<(String, Vec<u8>)>>, String> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut out: BTreeMap<Part, Vec<(String, Vec<u8>)>> = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let Some(name) = f.enclosed_name().map(|p| p.to_string_lossy().replace('\\', "/")) else { continue };
        if name == MANIFEST {
            continue;
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let (part, rest) = match name.split_once('/').and_then(|(a, b)| Part::from_folder(a).map(|p| (p, b.to_string()))) {
            Some(x) => x,
            None => {
                // an old flat bundle
                let base = name.rsplit('/').next().unwrap_or(&name).to_string();
                let part = if name.starts_with("themes/") {
                    Part::Settings
                } else if base.ends_with(&format!(".{}", crate::material_lib::LIB_EXT)) {
                    Part::MaterialLibs
                } else if base.ends_with(&format!(".{}", crate::artlib::ART_EXT)) {
                    Part::ArtLibs
                } else if let Some(p) = PARTS.into_iter().find(|p| files_of(*p).contains(&base.as_str())) {
                    p
                } else {
                    continue;
                };
                (part, if name.starts_with("themes/") { name.clone() } else { base })
            }
        };
        out.entry(part).or_default().push((rest, data));
    }
    Ok(out)
}

/// True when every file of the part is already here with the same contents.
fn same_as_here(part: Part, files: &[(String, Vec<u8>)]) -> bool {
    let here: BTreeMap<String, Vec<u8>> = local_files(part).into_iter().filter_map(|(n, p)| std::fs::read(p).ok().map(|d| (n, d))).collect();
    !files.is_empty() && files.iter().all(|(n, d)| here.get(n) == Some(d))
}

/// A free name in `dir` for `name`: "name (2).ext", "name (3).ext"…
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|q| !q.exists()).unwrap()
}

/// Devices: the bundle's are added to the ones here. Same name and same settings: skipped; same
/// name, other settings: added as "Nome (2)", and its cameras follow it.
pub fn merge_devices(here: &mut serde_json::Value, theirs: &serde_json::Value, cams_here: &mut serde_json::Map<String, serde_json::Value>, cams_theirs: &serde_json::Map<String, serde_json::Value>) -> usize {
    let name_of = |d: &serde_json::Value| d.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string();
    if !here.get("devices").is_some_and(|d| d.is_array()) {
        *here = serde_json::json!({ "devices": [], "default": null });
    }
    let list = here["devices"].as_array_mut().unwrap();
    let mut added = 0;
    for d in theirs.get("devices").and_then(|d| d.as_array()).into_iter().flatten() {
        if list.iter().any(|x| x == d) {
            continue;
        }
        let name = name_of(d);
        let mut d = d.clone();
        let mut new_name = name.clone();
        if list.iter().any(|x| name_of(x) == name) {
            new_name = (2..).map(|i| format!("{name} ({i})")).find(|n| !list.iter().any(|x| name_of(x) == *n)).unwrap();
            d["name"] = serde_json::Value::String(new_name.clone());
        }
        if let Some(c) = cams_theirs.get(&name) {
            cams_here.insert(new_name, c.clone());
        }
        list.push(d);
        added += 1;
    }
    added
}

/// Bring the ticked parts of a bundle in.
fn import_parts(app: &mut RayEtch, ctx: &egui::Context, files: &BTreeMap<Part, Vec<(String, Vec<u8>)>>, parts: &[Part]) -> Result<usize, String> {
    let dir = settings_dir().ok_or_else(|| tr("cartella delle impostazioni non trovata").to_string())?;
    crate::filemenu::backup_prefs();
    let mut n = 0;
    for &part in parts {
        let Some(list) = files.get(&part) else { continue };
        match part {
            Part::Devices => {
                let get = |name: &str| list.iter().find(|(n, _)| n == name).and_then(|(_, d)| serde_json::from_slice::<serde_json::Value>(d).ok());
                let mut here: serde_json::Value = crate::i18n::load_json("devices.json").unwrap_or(serde_json::Value::Null);
                let mut cams: serde_json::Map<String, serde_json::Value> = crate::i18n::load_json("cameras.json").unwrap_or_default();
                let cams_theirs = get("cameras.json").and_then(|v| v.as_object().cloned()).unwrap_or_default();
                if let Some(theirs) = get("devices.json") {
                    n += merge_devices(&mut here, &theirs, &mut cams, &cams_theirs);
                    crate::i18n::save_json("devices.json", &here);
                    crate::i18n::save_json("cameras.json", &cams);
                }
                // macros: the bundle's that aren't here yet are added
                if let Some(theirs) = get("macros.json").and_then(|v| v.as_array().cloned()) {
                    let mut mine: Vec<serde_json::Value> = crate::i18n::load_json("macros.json").unwrap_or_default();
                    for m in theirs {
                        if !mine.contains(&m) {
                            mine.push(m);
                        }
                    }
                    crate::i18n::save_json("macros.json", &mine);
                }
                app.device_list = crate::devices::DeviceList::load();
                app.macros = Default::default();
            }
            Part::MaterialLibs | Part::ArtLibs => {
                let mut paths = library_paths(part);
                for (name, data) in list {
                    let name = Path::new(name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    if name.is_empty() {
                        continue;
                    }
                    // the same library already open: nothing to do
                    if paths.iter().any(|p| std::fs::read(p).ok().as_ref() == Some(data)) {
                        continue;
                    }
                    let mut target = dir.join(&name);
                    if target.exists() && std::fs::read(&target).ok().as_ref() != Some(data) {
                        target = free_name(&dir, &name);
                    }
                    std::fs::write(&target, data).map_err(|e| e.to_string())?;
                    if !paths.contains(&target) {
                        paths.push(target);
                    }
                    n += 1;
                }
                if part == Part::MaterialLibs {
                    let cur: serde_json::Value = crate::i18n::load_json("material_libraries.json").unwrap_or(serde_json::Value::Null);
                    let current = cur.get("current").cloned().unwrap_or(serde_json::Value::Null);
                    crate::i18n::save_json("material_libraries.json", &serde_json::json!({ "paths": paths, "current": current }));
                    app.material_lib = Default::default();
                } else {
                    crate::i18n::save_json("art_libraries.json", &paths);
                    app.art = Default::default();
                }
            }
            _ => {
                for (name, data) in list {
                    let out = dir.join(name);
                    if let Some(parent) = out.parent() {
                        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    std::fs::write(&out, data).map_err(|e| e.to_string())?;
                    n += 1;
                }
                match part {
                    Part::Settings => app.apply_prefs(crate::prefs::Prefs::load(), ctx),
                    Part::Hotkeys => crate::hotkeys::reload(),
                    _ => {}
                }
            }
        }
    }
    app.menu_dirty = true;
    Ok(n)
}

/// The windows' state.
#[derive(Default)]
pub struct BundleUi {
    export: Option<[bool; 7]>,
    import: Option<Import>,
    backups: Option<Backups>,
}

struct Import {
    path: PathBuf,
    files: BTreeMap<Part, Vec<(String, Vec<u8>)>>,
    pick: [bool; 7],
    same: [bool; 7],
}

struct Backups {
    list: Vec<(String, PathBuf)>,
    picked: Option<usize>,
}

impl RayEtch {
    /// File › Pacchetti › Esporta pacchetto: the window with the parts to put in.
    pub fn export_bundle(&mut self) {
        self.bundles.export = Some([true; 7]);
    }

    /// File › Pacchetti › Importa pacchetto (or a bundle dropped on the window).
    pub fn import_bundle(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter(tr("Pacchetto RayEtch"), &[EXT, "zip"]).pick_file() {
            self.open_bundle(&p);
        }
    }

    pub fn open_bundle(&mut self, p: &Path) {
        match read_bundle(p) {
            Ok(files) if !files.is_empty() => {
                let mut pick = [false; 7];
                let mut same = [false; 7];
                for (i, part) in PARTS.iter().enumerate() {
                    if let Some(f) = files.get(part) {
                        same[i] = same_as_here(*part, f);
                        pick[i] = !same[i];
                    }
                }
                self.bundles.import = Some(Import { path: p.to_path_buf(), files, pick, same });
            }
            Ok(_) => self.status = tr("Il pacchetto non contiene niente che RayEtch sappia importare.").into(),
            Err(e) => self.status = trf("Importazione non riuscita: {}", &[&e]),
        }
    }

    /// File › Preferenze › Carica preferenze di backup.
    pub fn open_prefs_backups(&mut self) {
        let mut list: Vec<(String, PathBuf)> = Vec::new();
        if let Some(dir) = settings_dir().map(|d| d.join("backups")) {
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if let Some(day) = name.strip_prefix("prefs-").and_then(|s| s.strip_suffix(".json")).and_then(|d| d.parse::<i64>().ok()) {
                    list.push((day_text(day, &e.path()), e.path()));
                }
            }
        }
        list.sort_by(|a, b| b.1.cmp(&a.1));
        self.bundles.backups = Some(Backups { list, picked: None });
    }
}

/// "25/12/2026" for a backup (one is made a day).
fn day_text(day: i64, _p: &Path) -> String {
    let (y, m, d) = civil(day);
    format!("{d:02}/{m:02}/{y:04}")
}

/// Days since 1970-01-01 → year, month, day.
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The device names in a backup (devices-DAY.json beside prefs-DAY.json).
fn backup_devices(prefs: &Path) -> Option<Vec<String>> {
    let name = prefs.file_name()?.to_string_lossy().replace("prefs-", "devices-");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(prefs.with_file_name(name)).ok()?).ok()?;
    Some(v.get("devices")?.as_array()?.iter().filter_map(|d| d.get("name")?.as_str().map(String::from)).collect())
}

pub fn windows(app: &mut RayEtch, ctx: &egui::Context) {
    export_window(app, ctx);
    import_window(app, ctx);
    backups_window(app, ctx);
}

fn part_rows(ui: &mut egui::Ui, pick: &mut [bool; 7], enabled: impl Fn(usize) -> bool, note: impl Fn(usize) -> Option<&'static str>) {
    for (i, part) in PARTS.iter().enumerate() {
        ui.horizontal(|ui| {
            if enabled(i) {
                ui.checkbox(&mut pick[i], part.label());
            } else {
                // a part that can't be picked is shown unticked
                ui.add_enabled(false, egui::Checkbox::new(&mut false, part.label()));
            }
            if let Some(n) = note(i) {
                ui.label(RichText::new(n).small().color(crate::theme::p().text_dim));
            }
        });
    }
}

fn export_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut pick) = app.bundles.export else { return };
    let have: Vec<bool> = PARTS.iter().map(|p| !local_files(*p).is_empty()).collect();
    let (mut open, mut go, mut cancel) = (true, false, false);
    crate::theme::centered(ctx, "bundle_export", egui::Window::new(tr("Esporta pacchetto")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_min_width(420.0);
        ui.label(tr("Scegli cosa mettere nel pacchetto. I progetti non sono inclusi: copiali a parte."));
        ui.add_space(6.0);
        part_rows(ui, &mut pick, |i| have[i], |i| (!have[i]).then(|| tr("(niente da esportare)")));
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(crate::i18n::cancel()).clicked() {
                cancel = true;
            }
            let any = pick.iter().zip(&have).any(|(p, h)| *p && *h);
            if ui.add_enabled(any, egui::Button::new(tr("Esporta"))).clicked() {
                go = true;
            }
        });
    });
    if go {
        let parts: Vec<Part> = PARTS.iter().enumerate().filter(|(i, _)| pick[*i] && have[*i]).map(|(_, p)| *p).collect();
        if let Some(p) = rfd::FileDialog::new().add_filter(tr("Pacchetto RayEtch"), &[EXT]).set_file_name(format!("rayetch.{EXT}")).save_file() {
            app.status = match write_bundle(&p, &parts) {
                Ok(n) => trf("Pacchetto esportato ({} file): {}", &[&n, &p.display()]),
                Err(e) => trf("Esportazione non riuscita: {}", &[&e]),
            };
            app.bundles.export = None;
            return;
        }
    }
    app.bundles.export = if cancel || !open { None } else { Some(pick) };
}

fn import_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut imp) = app.bundles.import.take() else { return };
    let (mut open, mut go, mut cancel) = (true, false, false);
    let title = trf("Importa pacchetto: {}", &[&imp.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()]);
    crate::theme::centered(ctx, "bundle_import", egui::Window::new(title).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_min_width(460.0);
        ui.label(tr("Scegli cosa importare. Le parti uguali a quelle già presenti sono in grigio."));
        ui.add_space(6.0);
        let found: Vec<bool> = PARTS.iter().map(|p| imp.files.contains_key(p)).collect();
        let same = imp.same;
        part_rows(
            ui,
            &mut imp.pick,
            |i| found[i] && !same[i],
            |i| {
                if !found[i] {
                    Some(tr("(non nel pacchetto)"))
                } else if same[i] {
                    Some(tr("(già presente)"))
                } else {
                    match PARTS[i] {
                        Part::Devices => Some(tr("si aggiungono; un nome già usato diventa una copia")),
                        Part::MaterialLibs | Part::ArtLibs => Some(tr("si aggiungono; una libreria diversa con lo stesso nome diventa una copia")),
                        _ => Some(tr("sostituisce quelle attuali (copia di sicurezza in backups)")),
                    }
                }
            },
        );
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(crate::i18n::cancel()).clicked() {
                cancel = true;
            }
            if ui.add_enabled(imp.pick.iter().any(|p| *p), egui::Button::new(tr("Importa"))).clicked() {
                go = true;
            }
        });
    });
    if go {
        let parts: Vec<Part> = PARTS.iter().enumerate().filter(|(i, _)| imp.pick[*i]).map(|(_, p)| *p).collect();
        app.status = match import_parts(app, ctx, &imp.files, &parts) {
            Ok(n) => trf("Pacchetto importato ({} file). Alcune impostazioni si applicano al prossimo avvio.", &[&n]),
            Err(e) => trf("Importazione non riuscita: {}", &[&e]),
        };
        return;
    }
    if !(cancel || !open) {
        app.bundles.import = Some(imp);
    }
}

fn backups_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut b) = app.bundles.backups.take() else { return };
    let (mut open, mut load, mut cancel) = (true, false, false);
    crate::theme::centered(ctx, "prefs_backups", egui::Window::new(tr("Carica preferenze di backup")).open(&mut open).resizable(false).collapsible(false).fixed_size(egui::vec2(560.0, 340.0))).show(ctx, |ui| {
        ui.columns(2, |c| {
            c[0].label(RichText::new(tr("Copie automatiche")).strong());
            egui::Frame::group(c[0].style()).show(&mut c[0], |ui| {
                ui.set_min_size(egui::vec2(250.0, 250.0));
                egui::ScrollArea::vertical().id_salt("bk_list").max_height(250.0).show(ui, |ui| {
                    if b.list.is_empty() {
                        ui.label(tr("Nessuna copia ancora: RayEtch ne fa una al giorno."));
                    }
                    for (i, (when, _)) in b.list.iter().enumerate() {
                        if ui.selectable_label(b.picked == Some(i), when).clicked() {
                            b.picked = Some(i);
                        }
                    }
                });
            });
            c[1].label(RichText::new(tr("Dispositivi in questa copia")).strong());
            egui::Frame::group(c[1].style()).show(&mut c[1], |ui| {
                ui.set_min_size(egui::vec2(250.0, 250.0));
                match b.picked.and_then(|i| b.list.get(i)) {
                    None => {
                        ui.label(tr("Scegli una copia a sinistra."));
                    }
                    Some((_, p)) => match backup_devices(p) {
                        Some(d) if !d.is_empty() => {
                            for n in d {
                                ui.label(n);
                            }
                        }
                        Some(_) => {
                            ui.label(tr("(nessun dispositivo)"));
                        }
                        None => {
                            ui.label(tr("(questa copia ha solo le impostazioni)"));
                        }
                    },
                }
            });
        });
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(crate::i18n::cancel()).clicked() {
                cancel = true;
            }
            if ui.add_enabled(b.picked.is_some(), egui::Button::new(tr("Carica"))).clicked() {
                load = true;
            }
        });
    });
    if load {
        if let Some((_, p)) = b.picked.and_then(|i| b.list.get(i)).cloned() {
            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<crate::prefs::Prefs>(&s).map_err(|e| e.to_string())) {
                Ok(new) => {
                    app.apply_prefs(new, ctx);
                    app.prefs.save();
                    // the devices of that day come back too, when the copy has them
                    let dev = p.with_file_name(p.file_name().unwrap().to_string_lossy().replace("prefs-", "devices-"));
                    if let Some(dir) = settings_dir() {
                        if dev.is_file() && std::fs::copy(&dev, dir.join("devices.json")).is_ok() {
                            app.device_list = crate::devices::DeviceList::load();
                        }
                    }
                    app.menu_dirty = true;
                    app.status = trf("Preferenze caricate da {}", &[&p.display()]);
                }
                Err(e) => app.status = trf("File di preferenze non valido: {}", &[&e]),
            }
        }
        return;
    }
    if !(cancel || !open) {
        app.bundles.backups = Some(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_merge_as_copies_and_days_are_dates() {
        let mut here = serde_json::json!({ "devices": [{ "name": "A", "width": 400.0 }], "default": 0 });
        let theirs = serde_json::json!({ "devices": [{ "name": "A", "width": 400.0 }, { "name": "A", "width": 600.0 }, { "name": "B" }] });
        let mut cams = serde_json::Map::new();
        let mut cams_theirs = serde_json::Map::new();
        cams_theirs.insert("A".into(), serde_json::json!([1]));
        let n = merge_devices(&mut here, &theirs, &mut cams, &cams_theirs);
        assert_eq!(n, 2);
        let names: Vec<&str> = here["devices"].as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["A", "A (2)", "B"]);
        assert!(cams.contains_key("A (2)"));
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20812), (2026, 12, 25));
    }
}
