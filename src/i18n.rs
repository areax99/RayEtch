//! Translations. The Italian text is the key; English, Spanish, German and French sit beside it.
//! The language follows the system unless the person picks one in Impostazioni (saved on disk).

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    It = 0,
    En = 1,
    Es = 2,
    De = 3,
    Fr = 4,
    /// Simplified Chinese (zh-Hans), the person asked; its texts live in i18n_zh.rs
    Zh = 5,
}

pub const ALL: [Lang; 6] = [Lang::It, Lang::En, Lang::Es, Lang::De, Lang::Fr, Lang::Zh];

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::It => "it",
            Lang::En => "en",
            Lang::Es => "es",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::Zh => "zh",
        }
    }
    /// The language's own name, shown the same in every language.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::It => "Italiano",
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
            Lang::Zh => "简体中文",
        }
    }
    pub fn from_code(c: &str) -> Option<Lang> {
        let c = c.to_lowercase();
        let p = c.split(['-', '_']).next().unwrap_or("");
        ALL.into_iter().find(|l| l.code() == p)
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Lang {
    ALL[CURRENT.load(Ordering::Relaxed) as usize]
}

pub fn set(l: Lang) {
    CURRENT.store(l as u8, Ordering::Relaxed);
}

/// The system's language when it is one RayEtch speaks, otherwise English.
pub fn system_lang() -> Lang {
    sys_locale::get_locales().find_map(|l| Lang::from_code(&l)).unwrap_or(Lang::En)
}

/// Saved choice: None = follow the system.
pub fn load_choice() -> Option<Lang> {
    let s = std::fs::read_to_string(settings_path()?).ok()?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    v.get("language").and_then(|l| l.as_str()).and_then(Lang::from_code)
}

pub fn save_choice(choice: Option<Lang>) {
    let Some(p) = settings_path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let v = serde_json::json!({ "language": choice.map(|l| l.code()).unwrap_or("auto") });
    let _ = std::fs::write(p, v.to_string());
}

/// Defaults saved with Rendi predefinito, per layer index, beside the settings file.
/// Read a JSON file kept beside the settings (laser test settings and presets).
pub fn load_json<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    settings_path().and_then(|p| std::fs::read_to_string(p.with_file_name(name)).ok()).and_then(|s| serde_json::from_str(&s).ok())
}

/// A file kept beside the settings (its folder is made when missing).
pub fn settings_file(name: &str) -> Option<std::path::PathBuf> {
    let p = settings_path()?;
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    Some(p.with_file_name(name))
}

pub fn save_json<T: serde::Serialize>(name: &str, value: &T) {
    let Some(p) = settings_path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(value) {
        let _ = std::fs::write(p.with_file_name(name), s);
    }
}

pub fn load_cut_defaults() -> std::collections::HashMap<usize, crate::model::CutSetting> {
    settings_path()
        .and_then(|p| std::fs::read_to_string(p.with_file_name("cut_defaults.json")).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_cut_defaults(d: &std::collections::HashMap<usize, crate::model::CutSetting>) {
    let Some(p) = settings_path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(d) {
        let _ = std::fs::write(p.with_file_name("cut_defaults.json"), s);
    }
}

/// The system's app-data folder, like the original's settings folder (_GetSettingsFolder
/// 0x1009444e4: QStandardPaths::writableLocation(AppDataLocation)):
/// macOS ~/Library/Application Support/RayEtch, Windows %APPDATA%\RayEtch,
/// Linux $XDG_DATA_HOME/RayEtch (default ~/.local/share/RayEtch).
pub fn settings_folder() -> Option<std::path::PathBuf> {
    settings_path().and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

fn settings_path() -> Option<std::path::PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    let mut p = if cfg!(target_os = "macos") {
        let mut h = var("HOME")?;
        h.push("Library/Application Support");
        h
    } else if cfg!(windows) {
        var("APPDATA").or_else(|| var("USERPROFILE").map(|mut u| {
            u.push("AppData\\Roaming");
            u
        }))?
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|mut h| {
            h.push(".local/share");
            h
        }))?
    };
    // the program was called BeamForge before: its settings folder is copied over once, so
    // language, lasers, presets and window sizes carry on
    let old = p.join(OLD_SETTINGS_DIR);
    p.push("RayEtch");
    migrate_settings(&old, &p);
    p.push("settings.json");
    Some(p)
}

/// The settings folder's name before the program was renamed RayEtch.
const OLD_SETTINGS_DIR: &str = "BeamForge";

/// Copy the old settings folder's files into the new one when the new one doesn't exist yet
/// (once per run is checked; nothing is deleted).
fn migrate_settings(old: &std::path::Path, new: &std::path::Path) {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        if new.exists() || !old.is_dir() {
            return;
        }
        if std::fs::create_dir_all(new).is_err() {
            return;
        }
        if let Ok(rd) = std::fs::read_dir(old) {
            for e in rd.flatten() {
                let from = e.path();
                if from.is_file() {
                    let _ = std::fs::copy(&from, new.join(e.file_name()));
                }
            }
        }
    });
}

/// Decimal separator taken from the system locale, as the original does when it loads a
/// language (MainWindow::loadLanguage 0x100c40810: QLocale::system().decimalPoint()).
/// English, Chinese, Japanese and Korean locales use '.', the others ','.
pub fn decimal_char() -> char {
    static C: OnceLock<char> = OnceLock::new();
    *C.get_or_init(|| {
        let loc = sys_locale::get_locale().unwrap_or_default().to_lowercase();
        let lang = loc.split(['-', '_']).next().unwrap_or("");
        if ["en", "zh", "ja", "ko", "he", "th", ""].contains(&lang) { '.' } else { ',' }
    })
}

/// A number field that shows and accepts the system's decimal separator.
pub fn dv<'a, N: eframe::egui::emath::Numeric>(value: &'a mut N) -> eframe::egui::DragValue<'a> {
    let sep = decimal_char();
    eframe::egui::DragValue::new(value)
        .custom_formatter(move |v, range| {
            let s = eframe::egui::emath::format_with_decimals_in_range(v, range);
            if sep == '.' { s } else { s.replace('.', &sep.to_string()) }
        })
        .custom_parser(|s| s.trim().replace(',', ".").parse::<f64>().ok())
}

/// "Intervallo" as a range of sizes ("Seleziona cerchi"): the same Italian word as the line
/// interval, which other languages say differently.
pub fn range_word() -> &'static str {
    match current() {
        Lang::It => "Intervallo",
        Lang::En => "Range",
        Lang::Es => "Rango",
        Lang::De => "Bereich",
        Lang::Fr => "Plage",
        Lang::Zh => "范围",
    }
}

/// "Annulla" as the Cancel button of a dialog (the same Italian word as Undo).
pub fn cancel() -> &'static str {
    match current() {
        Lang::It => "Annulla",
        Lang::En => "Cancel",
        Lang::Es => "Cancelar",
        Lang::De => "Abbrechen",
        Lang::Fr => "Annuler",
        Lang::Zh => "取消",
    }
}

/// Translate a fixed Italian text.
pub fn tr(it: &'static str) -> &'static str {
    let l = current();
    if l == Lang::It {
        return it;
    }
    if l == Lang::Zh {
        // a text without Chinese yet falls back to English
        return zh_table().get(it).copied().or_else(|| table().get(it).map(|t| t[0])).unwrap_or(it);
    }
    table().get(it).map(|t| t[l as usize - 1]).unwrap_or(it)
}

fn zh_table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| crate::i18n_zh::ZH.iter().copied().collect())
}

/// Translate a text with `{}` placeholders, filled in order.
pub fn trf(it: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut parts = tr(it).split("{}");
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for (i, part) in parts.enumerate() {
        if let Some(a) = args.get(i) {
            out.push_str(&a.to_string());
        }
        out.push_str(part);
    }
    out
}

fn table() -> &'static HashMap<&'static str, [&'static str; 4]> {
    static T: OnceLock<HashMap<&'static str, [&'static str; 4]>> = OnceLock::new();
    T.get_or_init(|| ROWS.iter().map(|(k, v)| (*k, *v)).collect())
}

// (italiano, [english, español, deutsch, français])
static ROWS: &[(&str, [&str; 4])] = &[
    ("Il laser si ferma a ogni spaziatura lungo il tracciato e spara per il tempo del punto, invece di tagliare di continuo (controller DSP). Per una linea tratteggiata senza fermare la testa usa la Modalità perforazione.", ["The laser stops at every spacing along the path and fires for the dot time instead of cutting continuously (DSP controllers). For a dashed line without stopping the head, use Perforation Mode.", "El láser se detiene en cada espaciado a lo largo del trazado y dispara durante el tiempo del punto, en lugar de cortar de forma continua (controladores DSP). Para una línea discontinua sin detener el cabezal, usa el Modo perforación.", "Der Laser hält bei jedem Abstand entlang des Pfads an und feuert für die Punktzeit, statt durchgehend zu schneiden (DSP-Steuerungen). Für eine gestrichelte Linie ohne Anhalten des Kopfes den Perforationsmodus verwenden.", "Le laser s'arrête à chaque espacement le long du tracé et tire pendant la durée du point au lieu de couper en continu (contrôleurs DSP). Pour une ligne pointillée sans arrêter la tête, utilisez le mode perforation."]),
    ("Con tempo punto 0 ms il laser non si accende: imposta un tempo.", ["With a dot time of 0 ms the laser doesn't fire: set a time.", "Con un tiempo de punto de 0 ms el láser no se enciende: establece un tiempo.", "Bei einer Punktzeit von 0 ms feuert der Laser nicht: lege eine Zeit fest.", "Avec une durée de point de 0 ms, le laser ne tire pas : définissez une durée."]),
    ("RayEtch è aperto dalla cartella in cui è stato scaricato, e macOS non permette di sostituire quella copia nemmeno con la password. L'aggiornamento va nella cartella Applicazioni: da lì in poi apri RayEtch da Applicazioni.", ["RayEtch is running from the folder it was downloaded to, and macOS doesn't allow that copy to be replaced, even with the password. The update goes to the Applications folder: from then on, open RayEtch from Applications.", "RayEtch se ha abierto desde la carpeta en la que se descargó, y macOS no permite sustituir esa copia ni siquiera con la contraseña. La actualización va a la carpeta Aplicaciones: a partir de entonces abre RayEtch desde Aplicaciones.", "RayEtch läuft aus dem Ordner, in den es heruntergeladen wurde, und macOS erlaubt nicht, diese Kopie zu ersetzen, auch nicht mit dem Passwort. Das Update wird im Ordner Programme installiert: öffne RayEtch danach aus Programme.", "RayEtch est ouvert depuis le dossier où il a été téléchargé, et macOS ne permet pas de remplacer cette copie, même avec le mot de passe. La mise à jour va dans le dossier Applications : ouvrez ensuite RayEtch depuis Applications."]),
    ("La potenza minima serve solo alle immagini in Scala di grigi o Pass-through: le altre modalità incidono alla potenza massima.", ["Min power is only used by images in Grayscale or Pass-through: the other modes engrave at max power.", "La potencia mínima solo la usan las imágenes en Escala de grises o Paso directo: los demás modos graban a la potencia máxima.", "Die minimale Leistung wird nur von Bildern in Graustufen oder Durchreichen genutzt: die anderen Modi gravieren mit maximaler Leistung.", "La puissance minimale ne sert qu'aux images en Niveaux de gris ou Transfert direct : les autres modes gravent à la puissance maximale."]),
    ("Fessure trovate: {}", ["Slots found: {}", "Ranuras encontradas: {}", "Gefundene Schlitze: {}", "Fentes trouvées : {}"]),
    ("Ridimensiona le fessure", ["Resize slots", "Redimensionar ranuras", "Schlitze anpassen", "Redimensionner les fentes"]),
    ("Spessore del vecchio materiale", ["Old material thickness", "Grosor del material anterior", "Alte Materialstärke", "Épaisseur de l'ancien matériau"]),
    ("Spessore del nuovo materiale", ["New material thickness", "Grosor del material nuevo", "Neue Materialstärke", "Épaisseur du nouveau matériau"]),
    ("Tolleranza:", ["Tolerance:", "Tolerancia:", "Toleranz:", "Tolérance :"]),
    ("Regola:", ["Adjust:", "Ajustar:", "Anpassen:", "Ajuster :"]),
    ("Profondità della fessura", ["Slot depth", "Profundidad de la ranura", "Schlitztiefe", "Profondeur de la fente"]),
    ("Larghezza della fessura", ["Slot width", "Ancho de la ranura", "Schlitzbreite", "Largeur de la fente"]),
    ("Altezza linguetta", ["Tab height", "Altura de la lengüeta", "Laschenhöhe", "Hauteur de la languette"]),
    ("Applica", ["Apply", "Aplicar", "Anwenden", "Appliquer"]),
    ("Diametro", ["Diameter", "Diámetro", "Durchmesser", "Diamètre"]),
    ("Diametro max", ["Max diameter", "Diámetro máx.", "Max. Durchmesser", "Diamètre max"]),
    ("Dimensioni esatte", ["Exact size", "Tamaño exacto", "Genaue Größe", "Taille exacte"]),
    ("Numero del marker: da 0 a {}", ["Marker number: 0 to {}", "Número del marcador: de 0 a {}", "Markernummer: 0 bis {}", "Numéro du marqueur : de 0 à {}"]),
    // Generatore test del materiale: built-in presets
    ("CO2 - Test di taglio", ["CO2 - Cut test", "CO2 - Prueba de corte", "CO2 - Schneidtest", "CO2 - Test de découpe"]),
    ("CO2 - Test di incisione", ["CO2 - Engrave test", "CO2 - Prueba de grabado", "CO2 - Graviertest", "CO2 - Test de gravure"]),
    ("Diodo - Test di taglio", ["Diode - Cut test", "Diodo - Prueba de corte", "Diode - Schneidtest", "Diode - Test de découpe"]),
    ("Diodo - Test di incisione", ["Diode - Engrave test", "Diodo - Prueba de grabado", "Diode - Graviertest", "Diode - Test de gravure"]),
    ("Valori di partenza: controllali, poi usa Anteprima e Inquadra prima di avviare.", ["Starting values: check them, then use Preview and Frame before running.", "Valores iniciales: compruébalos y usa Vista previa y Encuadrar antes de iniciar.", "Startwerte: prüfe sie und nutze vor dem Start Vorschau und Umriss fahren.", "Valeurs de départ : vérifiez-les, puis utilisez Aperçu et Cadrer avant de lancer."]),
    // Libreria artistica
    ("Aggiunge alla libreria i disegni di uno o più file", ["Adds the drawings of one or more files to the library", "Añade a la biblioteca los dibujos de uno o más archivos", "Fügt der Bibliothek die Zeichnungen einer oder mehrerer Dateien hinzu", "Ajoute à la bibliothèque les dessins d'un ou plusieurs fichiers"]),
    ("Aggiungi grafica al progetto", ["Add art to project", "Añadir gráfico al proyecto", "Grafik zum Projekt hinzufügen", "Ajouter le graphisme au projet"]),
    ("Carica", ["Load", "Cargar", "Laden", "Charger"]),
    ("Chiude la libreria; il file resta", ["Closes the library; the file stays", "Cierra la biblioteca; el archivo se conserva", "Schließt die Bibliothek; die Datei bleibt erhalten", "Ferme la bibliothèque ; le fichier est conservé"]),
    ("Dimensione icona:", ["Icon size:", "Tamaño del icono:", "Symbolgröße:", "Taille des icônes :"]),
    ("Doppio clic: aggiungi al progetto", ["Double-click: add to project", "Doble clic: añadir al proyecto", "Doppelklick: zum Projekt hinzufügen", "Double-clic : ajouter au projet"]),
    ("File supportati", ["Supported files", "Archivos compatibles", "Unterstützte Dateien", "Fichiers pris en charge"]),
    ("Grafica", ["Art", "Gráfico", "Grafik", "Graphisme"]),
    ("Grafica {}", ["Art {}", "Gráfico {}", "Grafik {}", "Graphisme {}"]),
    ("Grafica «{}» aggiunta al progetto", ["Art “{}” added to the project", "Gráfico «{}» añadido al proyecto", "Grafik „{}“ zum Projekt hinzugefügt", "Graphisme « {} » ajouté au projet"]),
    ("Grafiche aggiunte alla libreria: {}", ["Art added to the library: {}", "Gráficos añadidos a la biblioteca: {}", "Der Bibliothek hinzugefügte Grafiken: {}", "Graphismes ajoutés à la bibliothèque : {}"]),
    ("Importa grafica dal progetto", ["Import art from project", "Importar gráfico del proyecto", "Grafik aus dem Projekt importieren", "Importer le graphisme du projet"]),
    ("Impossibile aprire la libreria: {}", ["Unable to open the library: {}", "No se puede abrir la biblioteca: {}", "Bibliothek kann nicht geöffnet werden: {}", "Impossible d'ouvrir la bibliothèque : {}"]),
    ("Nessuna libreria: premi Nuovo o Carica.", ["No library: press New or Load.", "Ninguna biblioteca: pulsa Nuevo o Cargar.", "Keine Bibliothek: Neu oder Laden drücken.", "Aucune bibliothèque : appuyez sur Nouveau ou Charger."]),
    ("Nuova libreria", ["New library", "Nueva biblioteca", "Neue Bibliothek", "Nouvelle bibliothèque"]),
    ("Ricerca...", ["Search...", "Buscar...", "Suchen...", "Rechercher..."]),
    ("Seleziona la grafica da aggiungere alla libreria.", ["Select the art to add to the library.", "Selecciona el gráfico que quieres añadir a la biblioteca.", "Wähle die Grafik aus, die der Bibliothek hinzugefügt werden soll.", "Sélectionnez le graphisme à ajouter à la bibliothèque."]),
    ("«{}» aggiunta alla libreria {}", ["“{}” added to the library {}", "«{}» añadido a la biblioteca {}", "„{}“ zur Bibliothek {} hinzugefügt", "« {} » ajouté à la bibliothèque {}"]),
    ("Clicca per scegliere la forma", ["Click to choose the shape", "Haz clic para elegir la forma", "Klicken, um die Form zu wählen", "Cliquez pour choisir la forme"]),
    ("Combina forme (2 oggetti selezionati): clicca per scegliere l'operazione", ["Combine shapes (2 selected objects): click to choose the operation", "Combinar formas (2 objetos seleccionados): haz clic para elegir la operación", "Formen kombinieren (2 ausgewählte Objekte): klicken, um die Operation zu wählen", "Combiner les formes (2 objets sélectionnés) : cliquez pour choisir l'opération"]),
    ("Combina forme", ["Combine shapes", "Combinar formas", "Formen kombinieren", "Combiner les formes"]),
    ("Combina forme (2 oggetti selezionati)", ["Combine shapes (2 selected objects)", "Combinar formas (2 objetos seleccionados)", "Formen kombinieren (2 ausgewählte Objekte)", "Combiner les formes (2 objets sélectionnés)"]),
    ("Unisci forme", ["Join shapes", "Unir formas", "Formen vereinen", "Réunir les formes"]),
    ("Sottrai forme", ["Cut out shape", "Restar formas", "Form ausschneiden", "Soustraire les formes"]),
    ("Interseca forme", ["Keep overlap", "Intersecar formas", "Überlappung behalten", "Garder le chevauchement"]),
    ("Sottrai al contrario", ["Cut out the other way", "Restar al revés", "Umgekehrt ausschneiden", "Soustraire à l'inverse"]),
    ("Assistente combinazione", ["Combine assistant", "Asistente de combinación", "Kombinations-Assistent", "Assistant de combinaison"]),
    ("Assistente combinazione…", ["Combine assistant…", "Asistente de combinación…", "Kombinations-Assistent…", "Assistant de combinaison…"]),
    ("Seleziona esattamente 2 oggetti (il primo scelto è quello da cui si sottrae).", ["Select exactly 2 objects (the first one picked is the one cut from).", "Selecciona exactamente 2 objetos (al primero elegido se le resta).", "Genau 2 Objekte auswählen (vom zuerst gewählten wird abgezogen).", "Sélectionnez exactement 2 objets (on soustrait du premier choisi)."]),
    ("Il risultato è vuoto: le forme non cambiano.", ["The result is empty: the shapes stay as they are.", "El resultado está vacío: las formas no cambian.", "Das Ergebnis ist leer: die Formen bleiben unverändert.", "Le résultat est vide : les formes ne changent pas."]),
    ("Scegli come combinare i 2 oggetti selezionati: il risultato compare subito sul disegno.", ["Choose how to combine the 2 selected objects: the result shows on the drawing right away.", "Elige cómo combinar los 2 objetos seleccionados: el resultado aparece enseguida en el dibujo.", "Wähle, wie die 2 ausgewählten Objekte kombiniert werden: das Ergebnis erscheint sofort in der Zeichnung.", "Choisissez comment combiner les 2 objets sélectionnés : le résultat s'affiche aussitôt sur le dessin."]),
    ("Unisci", ["Join", "Unir", "Vereinen", "Réunir"]),
    ("Interseca", ["Overlap", "Intersecar", "Überlappung", "Chevauchement"]),
    ("Primo − secondo", ["First − second", "Primero − segundo", "Erstes − zweites", "Premier − second"]),
    ("Secondo − primo", ["Second − first", "Segundo − primero", "Zweites − erstes", "Second − premier"]),
    ("Originali", ["Originals", "Originales", "Originale", "Originaux"]),
    ("Forme molto complesse: il risultato si vede al clic, non al passaggio del mouse.", ["Very complex shapes: the result shows on click, not on hover.", "Formas muy complejas: el resultado se ve al hacer clic, no al pasar el ratón.", "Sehr komplexe Formen: das Ergebnis erscheint beim Klicken, nicht beim Überfahren.", "Formes très complexes : le résultat s'affiche au clic, pas au survol."]),
    ("Triangolo", ["Triangle", "Triángulo", "Dreieck", "Triangle"]),
    ("Pentagono", ["Pentagon", "Pentágono", "Fünfeck", "Pentagone"]),
    ("Ottagono", ["Octagon", "Octógono", "Achteck", "Octogone"]),
    ("Stella", ["Star", "Estrella", "Stern", "Étoile"]),
    ("Stella doppia", ["Dual Star", "Estrella doble", "Doppelstern", "Étoile double"]),
    ("Punte", ["Points", "Puntas", "Zacken", "Branches"]),
    ("Raggio interno (%)", ["Inner radius (%)", "Radio interior (%)", "Innenradius (%)", "Rayon intérieur (%)"]),
    ("Raggio medio (%)", ["Middle radius (%)", "Radio medio (%)", "Mittlerer Radius (%)", "Rayon moyen (%)"]),
    ("Periferiche…", ["Devices…", "Dispositivos…", "Geräte…", "Périphériques…"]),
    ("Elenco periferiche personali", ["Personal device list", "Lista de dispositivos personales", "Persönliche Geräteliste", "Liste des périphériques personnels"]),
    ("Nessuna macchina", ["No Machine", "Ninguna máquina", "Keine Maschine", "Aucune machine"]),
    ("Usa «Trova il mio laser» o «Crea manualmente»", ["Use “Find My Laser” or “Create Manually”", "Usa «Buscar mi láser» o «Crear manualmente»", "„Meinen Laser finden“ oder „Manuell erstellen“ verwenden", "Utilisez « Trouver mon laser » ou « Créer manuellement »"]),
    ("Trova il mio laser", ["Find My Laser", "Buscar mi láser", "Meinen Laser finden", "Trouver mon laser"]),
    ("Crea manualmente", ["Create Manually", "Crear manualmente", "Manuell erstellen", "Créer manuellement"]),
    ("Importa", ["Import", "Importar", "Importieren", "Importer"]),
    ("Esporta", ["Export", "Exportar", "Exportieren", "Exporter"]),
    ("Rimuovi", ["Remove", "Quitar", "Entfernen", "Supprimer"]),
    ("File del dispositivo non valido", ["Invalid device file", "Archivo de dispositivo no válido", "Ungültige Gerätedatei", "Fichier de périphérique non valide"]),
    ("Il mio laser", ["My laser", "Mi láser", "Mein Laser", "Mon laser"]),
    ("porta automatica", ["automatic port", "puerto automático", "automatischer Port", "port automatique"]),
    ("Cerco i dispositivi collegati…", ["Scanning for connected devices…", "Buscando dispositivos conectados…", "Suche nach verbundenen Geräten…", "Recherche des périphériques connectés…"]),
    ("Provo {} a {} baud…", ["Trying {} at {} baud…", "Probando {} a {} baudios…", "Teste {} mit {} Baud…", "Essai de {} à {} bauds…"]),
    ("Nessun laser trovato.", ["No lasers found.", "No se encontró ningún láser.", "Kein Laser gefunden.", "Aucun laser trouvé."]),
    ("Trovati {} dispositivi.", ["Found {} devices.", "Se encontraron {} dispositivos.", "{} Geräte gefunden.", "{} périphériques trouvés."]),
    ("Collega il laser con il cavo USB e accendilo. RayEtch prova ogni porta USB e ascolta la risposta del controller.", ["Connect the laser with its USB cable and switch it on. RayEtch tries every USB port and listens for the controller's answer.", "Conecta el láser con el cable USB y enciéndelo. RayEtch prueba cada puerto USB y escucha la respuesta del controlador.", "Laser per USB-Kabel verbinden und einschalten. RayEtch prüft jeden USB-Port und wartet auf die Antwort des Controllers.", "Branchez le laser avec son câble USB et allumez-le. RayEtch essaie chaque port USB et écoute la réponse du contrôleur."]),
    ("Nessun controller ha risposto. Controlla cavo, alimentazione e driver USB, poi riprova, oppure crea il dispositivo a mano.", ["No controller answered. Check the cable, power and USB driver and try again, or create the device manually.", "Ningún controlador respondió. Revisa cable, alimentación y driver USB y vuelve a intentarlo, o crea el dispositivo manualmente.", "Kein Controller hat geantwortet. Kabel, Strom und USB-Treiber prüfen und erneut versuchen oder das Gerät manuell anlegen.", "Aucun contrôleur n'a répondu. Vérifiez le câble, l'alimentation et le pilote USB puis réessayez, ou créez le périphérique manuellement."]),
    ("In attesa di risposte…", ["Waiting for answers…", "Esperando respuestas…", "Warte auf Antworten…", "En attente de réponses…"]),
    ("area sconosciuta", ["unknown area", "área desconocida", "Bereich unbekannt", "zone inconnue"]),
    ("modalità laser attiva", ["laser mode on", "modo láser activo", "Lasermodus an", "mode laser activé"]),
    ("modalità laser spenta ($32=0)", ["laser mode off ($32=0)", "modo láser desactivado ($32=0)", "Lasermodus aus ($32=0)", "mode laser désactivé ($32=0)"]),
    ("Cerca di nuovo", ["Search again", "Buscar de nuevo", "Erneut suchen", "Rechercher à nouveau"]),
    ("Avanti", ["Next", "Siguiente", "Weiter", "Suivant"]),
    ("Modifica dispositivo", ["Edit device", "Editar dispositivo", "Gerät bearbeiten", "Modifier le périphérique"]),
    ("Nuovo dispositivo", ["New device", "Nuevo dispositivo", "Neues Gerät", "Nouveau périphérique"]),
    ("Controller", ["Controller", "Controlador", "Controller", "Contrôleur"]),
    ("Porta", ["Port", "Puerto", "Port", "Port"]),
    ("Automatica (la prima trovata)", ["Automatic (first one found)", "Automático (el primero encontrado)", "Automatisch (erster gefundener)", "Automatique (le premier trouvé)"]),
    ("Nessuna periferica: apri Periferiche", ["No devices: open Devices", "Sin dispositivos: abre Dispositivos", "Keine Geräte: Geräte öffnen", "Aucun périphérique : ouvrez Périphériques"]),
    ("CH340: probabilmente GRBL", ["CH340: probably GRBL", "CH340: probablemente GRBL", "CH340: wahrscheinlich GRBL", "CH340 : probablement GRBL"]),
    ("STM32: probabilmente Gerbil-STM", ["STM32: probably Gerbil-STM", "STM32: probablemente Gerbil-STM", "STM32: wahrscheinlich Gerbil-STM", "STM32 : probablement Gerbil-STM"]),
    ("Atmega: probabilmente GRBL, forse LPC", ["Atmega: probably GRBL, could be LPC", "Atmega: probablemente GRBL, quizá LPC", "Atmega: wahrscheinlich GRBL, evtl. LPC", "Atmega : probablement GRBL, peut-être LPC"]),
    ("Arduino Uno: probabilmente GRBL", ["Arduino Uno: probably GRBL", "Arduino Uno: probablemente GRBL", "Arduino Uno: wahrscheinlich GRBL", "Arduino Uno : probablement GRBL"]),
    ("FTDI: probabile Ruida / TopWisdom (forse GRBL)", ["FTDI: probably Ruida / TopWisdom (possibly GRBL)", "FTDI: probablemente Ruida / TopWisdom (quizá GRBL)", "FTDI: wahrscheinlich Ruida / TopWisdom (evtl. GRBL)", "FTDI : probablement Ruida / TopWisdom (peut-être GRBL)"]),
    // cut modes and options
    ("Linea", ["Line", "Línea", "Linie", "Ligne"]),
    ("Riempi", ["Fill", "Relleno", "Füllen", "Remplissage"]),
    ("Immagine", ["Image", "Imagen", "Bild", "Image"]),
    ("Soglia", ["Threshold", "Umbral", "Schwellwert", "Seuil"]),
    ("Retinato (Floyd-Steinberg)", ["Dithered (Floyd-Steinberg)", "Tramado (Floyd-Steinberg)", "Gerastert (Floyd-Steinberg)", "Tramé (Floyd-Steinberg)"]),
    ("Scala di grigi", ["Grayscale", "Escala de grises", "Graustufen", "Niveaux de gris"]),
    ("Modalità punto", ["Dot Mode", "Modo de puntos", "Punktmodus", "Mode point"]),
    ("Spaccato 3D", ["3D Sliced", "Corte 3D", "3D-Schnitt", "Tranches 3D"]),
    ("Modalità punto: si ferma su ogni punto e accende il laser a potenza costante, per un tempo che segue i grigi. Simile alla scala di grigi, più lento, ma con risultati eccellenti.", ["Dot Mode: stops on each dot and fires the laser at constant power, for a time that follows the greys. Like grayscale, slower, but with excellent results.", "Modo de puntos: se detiene en cada punto y enciende el láser a potencia constante, durante un tiempo que sigue los grises. Como la escala de grises, más lento, pero con resultados excelentes.", "Punktmodus: hält an jedem Punkt und feuert den Laser mit konstanter Leistung, so lange wie es der Grauton verlangt. Wie Graustufen, langsamer, aber mit hervorragenden Ergebnissen.", "Mode point : s'arrête sur chaque point et allume le laser à puissance constante, pendant un temps qui suit les gris. Comme les niveaux de gris, plus lent, mais avec d'excellents résultats."]),
    ("Spaccato 3D: per incisioni profonde da un'immagine in rilievo 3D in scala di grigi. Ogni passaggio incide una fetta: più scuro è il grigio, più passaggi lo incidono. Con 256 passaggi ogni livello di grigio ha il suo; con meno i livelli si raggruppano, con di più si ripetono per scavare più a fondo.", ["3D Sliced: for deep engraving from a grayscale 3D relief image. Each pass burns one slice: the darker the grey, the more passes burn it. With 256 passes each grey level gets its own; with fewer the levels are grouped, with more they repeat to cut deeper.", "Corte 3D: para grabados profundos a partir de una imagen en relieve 3D en escala de grises. Cada pasada graba una capa: cuanto más oscuro el gris, más pasadas lo graban. Con 256 pasadas cada nivel de gris tiene la suya; con menos los niveles se agrupan, con más se repiten para grabar más hondo.", "3D-Schnitt: für tiefe Gravuren aus einem 3D-Reliefbild in Graustufen. Jeder Durchgang graviert eine Schicht: je dunkler das Grau, desto mehr Durchgänge. Bei 256 Durchgängen hat jede Graustufe ihren eigenen; bei weniger werden Stufen zusammengefasst, bei mehr wiederholt, um tiefer zu gravieren.", "Tranches 3D : pour la gravure profonde d'une image en relief 3D en niveaux de gris. Chaque passe grave une tranche : plus le gris est foncé, plus il reçoit de passes. Avec 256 passes, chaque niveau de gris a la sienne ; avec moins, les niveaux sont regroupés ; avec plus, ils se répètent pour graver plus profond."]),
    ("Tempo punto (ms)", ["Dot time (ms)", "Tiempo de punto (ms)", "Punktzeit (ms)", "Durée du point (ms)"]),
    ("Spaziatura punti (mm)", ["Dot spacing (mm)", "Espaciado de puntos (mm)", "Punktabstand (mm)", "Espacement des points (mm)"]),
    ("Quanto resta acceso il laser su un punto nero; i grigi più chiari restano accesi meno", ["How long the laser fires on a black dot; lighter greys fire for less", "Cuánto tiempo se enciende el láser en un punto negro; los grises más claros, menos", "Wie lange der Laser auf einem schwarzen Punkt feuert; hellere Grautöne kürzer", "Durée d'allumage du laser sur un point noir ; les gris plus clairs moins longtemps"]),
    ("Distanza tra un punto e il successivo lungo la linea", ["Distance between one dot and the next along the line", "Distancia entre un punto y el siguiente a lo largo de la línea", "Abstand zwischen zwei Punkten entlang der Linie", "Distance entre un point et le suivant le long de la ligne"]),
    ("Spaccato 3D con un solo passaggio: ogni passaggio incide una fetta, aumentali per incidere in profondità", ["3D Sliced with a single pass: each pass burns one slice, add passes to engrave deeper", "Corte 3D con una sola pasada: cada pasada graba una capa, añade pasadas para grabar más profundo", "3D-Schnitt mit nur einem Durchgang: jeder Durchgang graviert eine Schicht, mehr Durchgänge gravieren tiefer", "Tranches 3D avec une seule passe : chaque passe grave une tranche, ajoutez des passes pour graver plus profond"]),
    ("Coordinate assolute", ["Absolute Coords", "Coordenadas absolutas", "Absolute Koordinaten", "Coordonnées absolues"]),
    ("Origine utente", ["User Origin", "Origen de usuario", "Benutzerursprung", "Origine utilisateur"]),
    ("Posizione corrente", ["Current Position", "Posición actual", "Aktuelle Position", "Position actuelle"]),
    // tools
    ("Seleziona", ["Select", "Seleccionar", "Auswählen", "Sélectionner"]),
    ("Disegna linee", ["Draw Lines", "Dibujar líneas", "Linien zeichnen", "Dessiner des lignes"]),
    ("Rettangolo", ["Rectangle", "Rectángulo", "Rechteck", "Rectangle"]),
    ("Ellisse", ["Ellipse", "Elipse", "Ellipse", "Ellipse"]),
    ("Poligono", ["Polygon", "Polígono", "Polygon", "Polygone"]),
    ("Testo", ["Text", "Texto", "Text", "Texte"]),
    ("Posiziona laser", ["Position Laser", "Posicionar láser", "Laser positionieren", "Positionner le laser"]),
    // menus
    ("File", ["File", "Archivo", "Datei", "Fichier"]),
    ("Nuovo", ["New", "Nuevo", "Neu", "Nouveau"]),
    ("Apri…", ["Open…", "Abrir…", "Öffnen…", "Ouvrir…"]),
    ("Salva", ["Save", "Guardar", "Speichern", "Enregistrer"]),
    ("Salva con nome…", ["Save As…", "Guardar como…", "Speichern unter…", "Enregistrer sous…"]),
    ("Importa…", ["Import…", "Importar…", "Importieren…", "Importer…"]),
    ("Esporta G-code…", ["Export G-code…", "Exportar G-code…", "G-Code exportieren…", "Exporter le G-code…"]),
    ("Esporta SVG…", ["Export SVG…", "Exportar SVG…", "SVG exportieren…", "Exporter en SVG…"]),
    ("Esci", ["Quit", "Salir", "Beenden", "Quitter"]),
    ("Modifica", ["Edit", "Editar", "Bearbeiten", "Édition"]),
    ("Annulla", ["Undo", "Deshacer", "Rückgängig", "Annuler"]),
    ("Ripeti", ["Redo", "Rehacer", "Wiederholen", "Rétablir"]),
    ("Taglia", ["Cut", "Cortar", "Ausschneiden", "Couper"]),
    ("Copia", ["Copy", "Copiar", "Kopieren", "Copier"]),
    ("Incolla", ["Paste", "Pegar", "Einfügen", "Coller"]),
    ("Duplica", ["Duplicate", "Duplicar", "Duplizieren", "Dupliquer"]),
    ("Elimina", ["Delete", "Eliminar", "Löschen", "Supprimer"]),
    ("Seleziona tutto", ["Select All", "Seleccionar todo", "Alles auswählen", "Tout sélectionner"]),
    ("Impostazioni dispositivo…", ["Device Settings…", "Ajustes del dispositivo…", "Geräteeinstellungen…", "Réglages de l'appareil…"]),
    ("Impostazioni dispositivo", ["Device Settings", "Ajustes del dispositivo", "Geräteeinstellungen", "Réglages de l'appareil"]),
    ("Strumenti", ["Tools", "Herramientas", "Werkzeuge", "Outils"]),
    ("Organizza", ["Arrange", "Organizar", "Anordnen", "Organiser"]),
    ("Raggruppa (Ctrl+G)", ["Group (Ctrl+G)", "Agrupar (Ctrl+G)", "Gruppieren (Strg+G)", "Grouper (Ctrl+G)"]),
    ("Separa (Ctrl+Shift+G)", ["Ungroup (Ctrl+Shift+G)", "Desagrupar (Ctrl+Mayús+G)", "Gruppierung aufheben (Strg+Umschalt+G)", "Dissocier (Ctrl+Maj+G)"]),
    ("Raggruppa (⌘G)", ["Group (⌘G)", "Agrupar (⌘G)", "Gruppieren (⌘G)", "Grouper (⌘G)"]),
    ("Separa (⇧⌘G)", ["Ungroup (⇧⌘G)", "Desagrupar (⇧⌘G)", "Gruppierung aufheben (⇧⌘G)", "Dissocier (⇧⌘G)"]),
    ("Raggruppa", ["Group", "Agrupar", "Gruppieren", "Grouper"]),
    ("Separa", ["Ungroup", "Desagrupar", "Gruppierung aufheben", "Dissocier"]),
    ("Allinea", ["Align", "Alinear", "Ausrichten", "Aligner"]),
    ("Allinea (all'ultimo selezionato)", ["Align (to the last selected)", "Alinear (al último seleccionado)", "Ausrichten (am zuletzt gewählten)", "Aligner (sur le dernier sélectionné)"]),
    ("Allinea a sinistra", ["Align Left", "Alinear a la izquierda", "Links ausrichten", "Aligner à gauche"]),
    ("Allinea a sinistra (all'ultimo selezionato)", ["Align Left (to the last selected)", "Alinear a la izquierda (al último seleccionado)", "Links ausrichten (am zuletzt gewählten)", "Aligner à gauche (sur le dernier sélectionné)"]),
    ("Allinea a destra", ["Align Right", "Alinear a la derecha", "Rechts ausrichten", "Aligner à droite"]),
    ("Allinea in alto", ["Align Top", "Alinear arriba", "Oben ausrichten", "Aligner en haut"]),
    ("Allinea in basso", ["Align Bottom", "Alinear abajo", "Unten ausrichten", "Aligner en bas"]),
    ("Allinea centri orizzontali", ["Align Horizontal Centers", "Alinear centros horizontales", "Horizontale Mitten ausrichten", "Aligner les centres horizontaux"]),
    ("Allinea centri verticali", ["Align Vertical Centers", "Alinear centros verticales", "Vertikale Mitten ausrichten", "Aligner les centres verticaux"]),
    ("Allinea centri", ["Align Centers", "Alinear centros", "Mitten ausrichten", "Aligner les centres"]),
    ("Distribuisci", ["Distribute", "Distribuir", "Verteilen", "Répartir"]),
    ("Spaziatura orizzontale", ["Horizontal Spacing", "Espaciado horizontal", "Abstand horiz.", "Espacement horizontal"]),
    ("Spaziatura verticale", ["Vertical Spacing", "Espaciado vertical", "Abstand vert.", "Espacement vertical"]),
    ("Centri orizzontali", ["Horizontal Centers", "Centros horizontales", "Horizontale Mitten", "Centres horizontaux"]),
    ("Centri verticali", ["Vertical Centers", "Centros verticales", "Vertikale Mitten", "Centres verticaux"]),
    ("Distribuisci spaziatura orizzontale", ["Distribute Horizontal Spacing", "Distribuir espaciado horizontal", "Horizontal gleichmäßig verteilen", "Répartir l'espacement horizontal"]),
    ("Distribuisci spaziatura verticale", ["Distribute Vertical Spacing", "Distribuir espaciado vertical", "Vertikal gleichmäßig verteilen", "Répartir l'espacement vertical"]),
    ("Distribuisci centri orizzontali", ["Distribute Horizontal Centers", "Distribuir centros horizontales", "Horizontale Mitten verteilen", "Répartir les centres horizontaux"]),
    ("Distribuisci centri verticali", ["Distribute Vertical Centers", "Distribuir centros verticales", "Vertikale Mitten verteilen", "Répartir les centres verticaux"]),
    ("Avvicina", ["Move Together", "Juntar", "Zusammenschieben", "Rapprocher"]),
    ("Orizzontalmente", ["Horizontally", "Horizontalmente", "Horizontal", "Horizontalement"]),
    ("Verticalmente", ["Vertically", "Verticalmente", "Vertikal", "Verticalement"]),
    ("Avvicina orizzontalmente", ["Move Together Horizontally", "Juntar horizontalmente", "Horizontal zusammenschieben", "Rapprocher horizontalement"]),
    ("Avvicina verticalmente", ["Move Together Vertically", "Juntar verticalmente", "Vertikal zusammenschieben", "Rapprocher verticalement"]),
    ("Specchia orizzontalmente", ["Mirror Horizontally", "Reflejar horizontalmente", "Horizontal spiegeln", "Miroir horizontal"]),
    ("Specchia verticalmente", ["Mirror Vertically", "Reflejar verticalmente", "Vertikal spiegeln", "Miroir vertical"]),
    ("Ruota 90° in senso orario", ["Rotate 90° Clockwise", "Girar 90° en sentido horario", "90° im Uhrzeigersinn drehen", "Rotation 90° horaire"]),
    ("Ruota 90° in senso antiorario", ["Rotate 90° Counter-clockwise", "Girar 90° en sentido antihorario", "90° gegen den Uhrzeigersinn drehen", "Rotation 90° antihoraire"]),
    ("Ruota 90° orario", ["Rotate 90° clockwise", "Girar 90° horario", "90° im Uhrzeigersinn", "Rotation 90° horaire"]),
    ("Centra orizzontalmente", ["Center Horizontally", "Centrar horizontalmente", "Horizontal zentrieren", "Centrer horizontalement"]),
    ("Centra verticalmente", ["Center Vertically", "Centrar verticalmente", "Vertikal zentrieren", "Centrer verticalement"]),
    ("Sposta al centro della pagina", ["Move to Page Center", "Mover al centro de la página", "In die Seitenmitte verschieben", "Déplacer au centre de la page"]),
    ("Centra nella pagina", ["Center on page", "Centrar en la página", "Auf der Seite zentrieren", "Centrer sur la page"]),
    ("Strumenti laser", ["Laser Tools", "Herramientas láser", "Laser-Werkzeuge", "Outils laser"]),
    ("Anteprima", ["Preview", "Vista previa", "Vorschau", "Aperçu"]),
    ("Inquadra", ["Frame", "Encuadrar", "Umriss fahren", "Cadrer"]),
    ("Inquadra forme", ["Rubber-band frame", "Encuadrar formas", "Formumriss fahren", "Cadrer les formes"]),
    ("Percorre col laser spento il contorno che avvolge le forme, alla velocità del pannello Sposta.", ["Traces the boundary around the shapes with the beam off, at the Move panel speed.", "Recorre con el láser apagado el contorno que envuelve las formas, a la velocidad del panel Mover.", "Fährt bei ausgeschaltetem Laser die Hülle um die Formen ab, mit der Geschwindigkeit des Bewegen-Felds.", "Parcourt laser éteint le contour qui entoure les formes, à la vitesse du panneau Déplacer."]),
    ("In cerca del laser…", ["Looking for the laser…", "Buscando el láser…", "Suche Laser…", "Recherche du laser…"]),
    ("Nessun laser trovato: collegalo con il cavo USB oppure usa Salva G-code.", ["No laser found: plug it in with the USB cable or use Save G-code.", "No se encontró ningún láser: conéctalo con el cable USB o usa Guardar G-code.", "Kein Laser gefunden: per USB-Kabel anschließen oder G-Code speichern verwenden.", "Aucun laser trouvé : branchez-le avec le câble USB ou utilisez Enregistrer le G-code."]),
    ("Nessun laser trovato: collegalo con il cavo USB.", ["No laser found: plug it in with the USB cable.", "No se encontró ningún láser: conéctalo con el cable USB.", "Kein Laser gefunden: per USB-Kabel anschließen.", "Aucun laser trouvé : branchez-le avec le câble USB."]),
    ("Home ($H)", ["Home ($H)", "Inicio ($H)", "Referenzfahrt ($H)", "Origine machine ($H)"]),
    ("Sblocca ($X)", ["Unlock ($X)", "Desbloquear ($X)", "Entsperren ($X)", "Déverrouiller ($X)"]),
    ("Finestra", ["Window", "Ventana", "Fenster", "Fenêtre"]),
    ("Adatta alla pagina", ["Zoom to Page", "Ajustar a la página", "An Seite anpassen", "Ajuster à la page"]),
    ("Ingrandisci", ["Zoom In", "Acercar", "Vergrößern", "Zoom avant"]),
    ("Riduci", ["Zoom Out", "Alejar", "Verkleinern", "Zoom arrière"]),
    ("Laser", ["Laser", "Láser", "Laser", "Laser"]),
    ("Sposta", ["Move", "Mover", "Bewegen", "Déplacer"]),
    ("Console", ["Console", "Consola", "Konsole", "Console"]),
    ("Proprietà forma", ["Shape Properties", "Propiedades de forma", "Formeigenschaften", "Propriétés de la forme"]),
    ("Compilato il:", ["Built on:", "Compilado el:", "Erstellt am:", "Compilé le :"]),
    ("Componenti di terze parti", ["Third-party components", "Componentes de terceros", "Komponenten von Drittanbietern", "Composants tiers"]),
    ("Tema", ["Theme", "Tema", "Design", "Thème"]),
    ("Scuro", ["Dark", "Oscuro", "Dunkel", "Sombre"]),
    ("Chiaro", ["Light", "Claro", "Hell", "Clair"]),
    ("Reimposta disposizione predefinita", ["Reset to Default Layout", "Restablecer diseño predeterminado", "Standardlayout wiederherstellen", "Rétablir la disposition par défaut"]),
    ("Forma", ["Shape", "Forma", "Form", "Forme"]),
    ("Aiuto", ["Help", "Ayuda", "Hilfe", "Aide"]),
    ("Guida", ["Help", "Ayuda", "Hilfe", "Aide"]),
    ("Informazioni su RayEtch", ["About RayEtch", "Acerca de RayEtch", "Über RayEtch", "À propos de RayEtch"]),
    ("Servizi", ["Services", "Servicios", "Dienste", "Services"]),
    ("Nascondi RayEtch", ["Hide RayEtch", "Ocultar RayEtch", "RayEtch ausblenden", "Masquer RayEtch"]),
    ("Nascondi altre", ["Hide Others", "Ocultar otros", "Andere ausblenden", "Masquer les autres"]),
    ("Mostra tutte", ["Show All", "Mostrar todo", "Alle einblenden", "Tout afficher"]),
    ("Punto di riferimento: posizione, dimensioni e rotazione partono da qui", ["Reference point: position, size and rotation work from here", "Punto de referencia: posición, tamaño y rotación parten de aquí", "Bezugspunkt: Position, Größe und Drehung gehen von hier aus", "Point de référence : position, taille et rotation partent d'ici"]),
    ("Seleziona almeno 2 oggetti: prendono la misura dell'ultimo selezionato.", ["Select at least 2 objects: they take the size of the last one selected.", "Selecciona al menos 2 objetos: toman la medida del último seleccionado.", "Wähle mindestens 2 Objekte: sie übernehmen die Größe des zuletzt gewählten.", "Sélectionnez au moins 2 objets : ils prennent la taille du dernier sélectionné."]),
    ("Stessa larghezza", ["Same width", "Mismo ancho", "Gleiche Breite", "Même largeur"]),
    ("Stessa altezza", ["Same height", "Misma altura", "Gleiche Höhe", "Même hauteur"]),
    ("Stessa larghezza (dell'ultimo selezionato; Maiusc: in proporzione)", ["Make same width (as the last selected; Shift: keep proportions)", "Mismo ancho (del último seleccionado; Mayús: proporcional)", "Gleiche Breite (wie das zuletzt gewählte; Umschalt: proportional)", "Même largeur (que le dernier sélectionné ; Maj : proportionnel)"]),
    ("Stessa altezza (dell'ultimo selezionato; Maiusc: in proporzione)", ["Make same height (as the last selected; Shift: keep proportions)", "Misma altura (del último seleccionado; Mayús: proporcional)", "Gleiche Höhe (wie das zuletzt gewählte; Umschalt: proportional)", "Même hauteur (que le dernier sélectionné ; Maj : proportionnel)"]),
    ("Offset", ["Offset", "Desplazamiento", "Versatz", "Décalage"]),
    ("Offset…", ["Offset…", "Desplazamiento…", "Versatz…", "Décalage…"]),
    ("Offset (crea un contorno a distanza dalle forme selezionate)", ["Offset (make an outline at a distance from the selected shapes)", "Desplazamiento (crea un contorno a distancia de las formas seleccionadas)", "Versatz (erzeugt eine Kontur im Abstand zu den gewählten Formen)", "Décalage (crée un contour à distance des formes sélectionnées)"]),
    ("Distanza offset", ["Offset distance", "Distancia", "Versatzabstand", "Distance de décalage"]),
    ("Direzione", ["Direction", "Dirección", "Richtung", "Direction"]),
    ("Esterno", ["Outward", "Exterior", "Nach außen", "Extérieur"]),
    ("Interno", ["Inward", "Interior", "Nach innen", "Intérieur"]),
    ("Entrambe", ["Both", "Ambos", "Beide", "Les deux"]),
    ("Stile angolo", ["Corner style", "Estilo de esquina", "Eckenstil", "Style d'angle"]),
    ("Arrotondato", ["Rounded", "Redondeado", "Abgerundet", "Arrondi"]),
    ("Smussatura", ["Square", "Biselado", "Abgeschrägt", "Biseau"]),
    ("Angolo vivo", ["Mitered", "Inglete", "Spitz", "Pointu"]),
    ("Solo forme esterne", ["Outer shapes only", "Solo formas exteriores", "Nur äußere Formen", "Formes extérieures seulement"]),
    ("Seleziona oggetti risultanti", ["Select resulting objects", "Seleccionar objetos resultantes", "Ergebnisobjekte auswählen", "Sélectionner les objets obtenus"]),
    ("Elimina oggetti originali", ["Delete original objects", "Eliminar objetos originales", "Originalobjekte löschen", "Supprimer les objets d'origine"]),
    ("Ottimizza / Semplifica risultati", ["Optimize / Simplify results", "Optimizar / Simplificar resultados", "Ergebnisse optimieren / vereinfachen", "Optimiser / Simplifier les résultats"]),
    ("Alcune forme selezionate si sovrappongono: l'offset viene applicato a ciascuna separatamente.", ["Some of the selected shapes overlap: the offset is applied to each one separately.", "Algunas formas seleccionadas se superponen: el desplazamiento se aplica a cada una por separado.", "Einige gewählte Formen überlappen: der Versatz wird auf jede einzeln angewendet.", "Certaines formes sélectionnées se chevauchent : le décalage est appliqué à chacune séparément."]),
    ("Seleziona una o più forme da cui creare l'offset.", ["Select one or more shapes to offset.", "Selecciona una o más formas para desplazar.", "Wähle eine oder mehrere Formen für den Versatz.", "Sélectionnez une ou plusieurs formes à décaler."]),
    ("L'offset non ha prodotto forme.", ["The offset produced no shapes.", "El desplazamiento no produjo formas.", "Der Versatz hat keine Formen erzeugt.", "Le décalage n'a produit aucune forme."]),
    ("Offset: create {} forme", ["Offset: {} shapes created", "Desplazamiento: {} formas creadas", "Versatz: {} Formen erstellt", "Décalage : {} formes créées"]),
    ("Test intervallo", ["Interval Test", "Prueba de intervalo", "Intervalltest", "Test d'intervalle"]),
    ("Test materiale", ["Material Test", "Prueba de material", "Materialtest", "Test de matériau"]),
    ("Test di intervallo", ["Interval Test", "Prueba de intervalo", "Intervalltest", "Test d'intervalle"]),
    ("Generatore test del materiale", ["Material Test Generator", "Generador de prueba de material", "Materialtest-Generator", "Générateur de test de matériau"]),
    ("Potenza", ["Power", "Potencia", "Leistung", "Puissance"]),
    ("Intervallo", ["Interval", "Intervalo", "Intervall", "Intervalle"]),
    ("Passate", ["Passes", "Pasadas", "Durchgänge", "Passes"]),
    ("Frequenza", ["Frequency", "Frecuencia", "Frequenz", "Fréquence"]),
    ("Velocità:", ["Speed:", "Velocidad:", "Geschwindigkeit:", "Vitesse :"]),
    ("Potenza:", ["Power:", "Potencia:", "Leistung:", "Puissance :"]),
    ("Passi:", ["Steps:", "Pasos:", "Schritte:", "Étapes :"]),
    ("Dimensione:", ["Size:", "Tamaño:", "Größe:", "Taille :"]),
    ("Intervallo min:", ["Min interval:", "Intervalo mín.:", "Min. Intervall:", "Intervalle min :"]),
    ("Intervallo massimo:", ["Max interval:", "Intervalo máx.:", "Max. Intervall:", "Intervalle max :"]),
    ("Riempimento semplice", ["Simple fill", "Relleno simple", "Einfache Füllung", "Remplissage simple"]),
    ("Immagine dithering", ["Dithered image", "Imagen con tramado", "Gerastertes Bild", "Image tramée"]),
    ("Frame", ["Frame", "Encuadrar", "Rahmen", "Cadrer"]),
    ("Avvio", ["Start", "Iniciar", "Start", "Démarrer"]),
    ("Riprendi", ["Resume", "Reanudar", "Fortsetzen", "Reprendre"]),
    ("Pausa", ["Pause", "Pausa", "Pause", "Pause"]),
    ("Stop", ["Stop", "Detener", "Stopp", "Arrêt"]),
    ("Invia", ["Send", "Enviar", "Senden", "Envoyer"]),
    ("Invia il test al laser e avvialo", ["Send the test to the laser and start it", "Enviar la prueba al láser e iniciarla", "Test an den Laser senden und starten", "Envoyer le test au laser et le lancer"]),
    ("Impostazioni predefinite", ["Presets", "Ajustes predefinidos", "Voreinstellungen", "Préréglages"]),
    ("-----Impostazioni predefinite integrate-----", ["-----Built-in presets-----", "-----Ajustes integrados-----", "-----Integrierte Voreinstellungen-----", "-----Préréglages intégrés-----"]),
    ("-------Impostazioni predefinite utente-------", ["-------User presets-------", "-------Ajustes de usuario-------", "-------Benutzer-Voreinstellungen-------", "-------Préréglages utilisateur-------"]),
    ("Salva come impostazione predefinita utente (usa il Titolo come nome)", ["Save as user preset (the Title is its name)", "Guardar como ajuste de usuario (el Título es el nombre)", "Als Benutzer-Voreinstellung speichern (Titel als Name)", "Enregistrer comme préréglage (le Titre est le nom)"]),
    ("Elimina l'impostazione predefinita utente scelta", ["Delete the chosen user preset", "Eliminar el ajuste de usuario elegido", "Gewählte Benutzer-Voreinstellung löschen", "Supprimer le préréglage choisi"]),
    ("Impostazione {}", ["Preset {}", "Ajuste {}", "Voreinstellung {}", "Préréglage {}"]),
    ("Titolo", ["Title", "Título", "Titel", "Titre"]),
    ("Verticale / Righe", ["Vertical / Rows", "Vertical / Filas", "Vertikal / Zeilen", "Vertical / Lignes"]),
    ("Orizzontale / Colonne", ["Horizontal / Columns", "Horizontal / Columnas", "Horizontal / Spalten", "Horizontal / Colonnes"]),
    ("Cont.:", ["Count:", "Cant.:", "Anzahl:", "Nombre :"]),
    ("Param.:", ["Param:", "Parám.:", "Param.:", "Param. :"]),
    ("Min:", ["Min:", "Mín:", "Min:", "Min :"]),
    ("Max:", ["Max:", "Máx:", "Max:", "Max :"]),
    ("Larghezza:", ["Width:", "Ancho:", "Breite:", "Largeur :"]),
    ("Altezza:", ["Height:", "Alto:", "Höhe:", "Hauteur :"]),
    ("Centro X:", ["Center X:", "Centro X:", "Mitte X:", "Centre X :"]),
    ("Centro Y:", ["Center Y:", "Centro Y:", "Mitte Y:", "Centre Y :"]),
    ("Per usare questa impostazione, l'origine deve essere 'Coordinate assolute'.", ["Origin mode must be 'Absolute Coords' to enable this setting.", "El origen debe ser 'Coordenadas absolutas' para usar este ajuste.", "Der Ursprung muss 'Absolute Koordinaten' sein, um dies zu nutzen.", "L'origine doit être 'Coordonnées absolues' pour ce réglage."]),
    ("Dimensione uscita: {} x {} mm", ["Output size: {} x {} mm", "Tamaño de salida: {} x {} mm", "Ausgabegröße: {} x {} mm", "Taille de sortie : {} x {} mm"]),
    ("Modifica impostazione materiale", ["Edit material setting", "Editar ajuste de material", "Materialeinstellung bearbeiten", "Modifier le réglage matériau"]),
    ("Modifica impostazione testo", ["Edit text setting", "Editar ajuste de texto", "Texteinstellung bearbeiten", "Modifier le réglage texte"]),
    ("Modifica impostazione bordo", ["Edit border setting", "Editar ajuste de borde", "Rahmeneinstellung bearbeiten", "Modifier le réglage bordure"]),
    ("Impostazione materiale (le celle variano i parametri scelti sopra)", ["Material setting (cells vary the parameters chosen above)", "Ajuste de material (las celdas varían los parámetros elegidos)", "Materialeinstellung (Zellen variieren die gewählten Parameter)", "Réglage matériau (les cellules varient les paramètres choisis)"]),
    ("Impostazione testo", ["Text setting", "Ajuste de texto", "Texteinstellung", "Réglage texte"]),
    ("Impostazione bordo", ["Border setting", "Ajuste de borde", "Rahmeneinstellung", "Réglage bordure"]),
    ("Abilita testo", ["Enable text", "Activar texto", "Text aktivieren", "Activer le texte"]),
    ("Abilita bordo", ["Enable border", "Activar borde", "Rahmen aktivieren", "Activer la bordure"]),
    ("Distanza taglio: {} mm (~{})   Spostamenti rapidi: {} mm (~{})   Tempo totale stimato: {}", ["Cut distance: {} mm (~{})   Rapid moves: {} mm (~{})   Total time estimated: {}", "Distancia de corte: {} mm (~{})   Movimientos rápidos: {} mm (~{})   Tiempo total estimado: {}", "Schnittlänge: {} mm (~{})   Eilgänge: {} mm (~{})   Geschätzte Gesamtzeit: {}", "Distance de coupe : {} mm (~{})   Déplacements rapides : {} mm (~{})   Durée totale estimée : {}"]),
    ("Velocità di riproduzione", ["Playback speed", "Velocidad de reproducción", "Wiedergabegeschwindigkeit", "Vitesse de lecture"]),
    ("Mostra movimenti trasversali", ["Show traversal moves", "Mostrar movimientos de desplazamiento", "Leerfahrten anzeigen", "Afficher les déplacements"]),
    ("Ombreggia in base alla potenza", ["Shade according to power", "Sombrear según la potencia", "Nach Leistung schattieren", "Ombrer selon la puissance"]),
    ("Inverti", ["Invert", "Invertir", "Invertieren", "Inverser"]),
    ("Mostra legenda", ["Show legend", "Mostrar leyenda", "Legende anzeigen", "Afficher la légende"]),
    ("Riproduci", ["Play", "Reproducir", "Abspielen", "Lire"]),
    ("Salva immagine", ["Save image", "Guardar imagen", "Bild speichern", "Enregistrer l'image"]),
    ("Comincia qui", ["Start here", "Empezar aquí", "Hier beginnen", "Commencer ici"]),
    ("Avvia da qui", ["Start from here", "Iniciar desde aquí", "Ab hier starten", "Démarrer d'ici"]),
    ("Salva G-code da qui", ["Save G-code from here", "Guardar G-code desde aquí", "G-Code ab hier speichern", "Enregistrer le G-code d'ici"]),
    ("Salvare il progetto?", ["Save Project?", "¿Guardar el proyecto?", "Projekt speichern?", "Enregistrer le projet ?"]),
    ("Il progetto è stato modificato.\n\nVuoi salvarlo prima di chiuderlo?", ["Your project has been modified.\n\nWould you like to save it before closing?", "El proyecto ha sido modificado.\n\n¿Quieres guardarlo antes de cerrarlo?", "Das Projekt wurde geändert.\n\nMöchtest du es vor dem Schließen speichern?", "Le projet a été modifié.\n\nVoulez-vous l'enregistrer avant de le fermer ?"]),
    ("Non salvare", ["Don't Save", "No guardar", "Nicht speichern", "Ne pas enregistrer"]),
    ("Esci da RayEtch", ["Quit RayEtch", "Salir de RayEtch", "RayEtch beenden", "Quitter RayEtch"]),
    ("Annulla (⌘Z)", ["Undo (⌘Z)", "Deshacer (⌘Z)", "Rückgängig (⌘Z)", "Annuler (⌘Z)"]),
    ("Ripeti (⇧⌘Z)", ["Redo (⇧⌘Z)", "Rehacer (⇧⌘Z)", "Wiederholen (⇧⌘Z)", "Rétablir (⇧⌘Z)"]),
    ("Taglia (⌘X)", ["Cut (⌘X)", "Cortar (⌘X)", "Ausschneiden (⌘X)", "Couper (⌘X)"]),
    ("Copia (⌘C)", ["Copy (⌘C)", "Copiar (⌘C)", "Kopieren (⌘C)", "Copier (⌘C)"]),
    ("Incolla (⌘V)", ["Paste (⌘V)", "Pegar (⌘V)", "Einfügen (⌘V)", "Coller (⌘V)"]),
    ("Duplica (⌘D)", ["Duplicate (⌘D)", "Duplicar (⌘D)", "Duplizieren (⌘D)", "Dupliquer (⌘D)"]),
    ("Elimina (⌫)", ["Delete (⌫)", "Eliminar (⌫)", "Löschen (⌫)", "Supprimer (⌫)"]),
    ("Seleziona tutto (⌘A)", ["Select All (⌘A)", "Seleccionar todo (⌘A)", "Alles auswählen (⌘A)", "Tout sélectionner (⌘A)"]),
    ("Riduci a icona", ["Minimize", "Minimizar", "Im Dock ablegen", "Placer dans le Dock"]),
    ("Schermo intero", ["Full Screen", "Pantalla completa", "Vollbild", "Plein écran"]),
    ("Impostazioni…", ["Settings…", "Ajustes…", "Einstellungen…", "Réglages…"]),
    ("Impostazioni", ["Settings", "Ajustes", "Einstellungen", "Réglages"]),
    ("Lingua", ["Language", "Idioma", "Sprache", "Langue"]),
    ("Automatica (lingua di sistema)", ["Automatic (system language)", "Automático (idioma del sistema)", "Automatisch (Systemsprache)", "Automatique (langue du système)"]),
    ("La lingua cambia subito in tutta l'app e viene ricordata.", ["The language changes right away everywhere and is remembered.", "El idioma cambia al instante en toda la app y se recuerda.", "Die Sprache ändert sich sofort überall und wird gespeichert.", "La langue change aussitôt partout et est mémorisée."]),
    ("Lingua di sistema rilevata: {}", ["Detected system language: {}", "Idioma del sistema detectado: {}", "Erkannte Systemsprache: {}", "Langue du système détectée : {}"]),
    // toolbar
    ("Nuovo progetto", ["New project", "Nuevo proyecto", "Neues Projekt", "Nouveau projet"]),
    ("Apri progetto", ["Open project", "Abrir proyecto", "Projekt öffnen", "Ouvrir un projet"]),
    ("Importa SVG o immagine", ["Import SVG or image", "Importar SVG o imagen", "SVG oder Bild importieren", "Importer un SVG ou une image"]),
    ("Esporta G-code", ["Export G-code", "Exportar G-code", "G-Code exportieren", "Exporter le G-code"]),
    ("Anteprima del lavoro (Alt+P)", ["Job preview (Alt+P)", "Vista previa del trabajo (Alt+P)", "Auftragsvorschau (Alt+P)", "Aperçu du travail (Alt+P)"]),
    ("○ Nessun laser collegato", ["○ No laser connected", "○ Ningún láser conectado", "○ Kein Laser verbunden", "○ Aucun laser connecté"]),
    // numeric bar
    ("Blocca proporzioni", ["Lock aspect ratio", "Bloquear proporciones", "Seitenverhältnis sperren", "Verrouiller les proportions"]),
    ("Larghezza", ["Width", "Ancho", "Breite", "Largeur"]),
    ("Altezza", ["Height", "Alto", "Höhe", "Hauteur"]),
    ("Ruota", ["Rotate", "Girar", "Drehen", "Rotation"]),
    ("Carattere", ["Font", "Fuente", "Schrift", "Police"]),
    ("Lati", ["Sides", "Lados", "Seiten", "Côtés"]),
    ("Lati del poligono", ["Polygon sides", "Lados del polígono", "Polygonseiten", "Côtés du polygone"]),
    // status and palette
    ("{} forme · {} selezionate", ["{} shapes · {} selected", "{} formas · {} seleccionadas", "{} Formen · {} ausgewählt", "{} formes · {} sélectionnées"]),
    ("RayEtch 1.0 · software libero, licenza Apache 2.0", ["RayEtch 1.0 · free software, Apache 2.0 licence", "RayEtch 1.0 · software libre, licencia Apache 2.0", "RayEtch 1.0 · freie Software, Apache-2.0-Lizenz", "RayEtch 1.0 · logiciel libre, licence Apache 2.0"]),
    ("Livello strumento (non viene inciso)", ["Tool layer (not burned)", "Capa de herramienta (no se graba)", "Werkzeugebene (wird nicht gelasert)", "Calque outil (non gravé)"]),
    ("Assegna il livello alle forme selezionate", ["Assign this layer to the selected shapes", "Asignar la capa a las formas seleccionadas", "Ebene den ausgewählten Formen zuweisen", "Attribuer le calque aux formes sélectionnées"]),
    // cuts / layers
    ("Tagli / Livelli", ["Cuts / Layers", "Cortes / Capas", "Schnitte / Ebenen", "Découpes / Calques"]),
    ("Livello", ["Layer", "Capa", "Ebene", "Calque"]),
    ("Modalità", ["Mode", "Modo", "Modus", "Mode"]),
    ("Un'immagine resta in modalità Immagine", ["A picture stays on Image mode", "Una imagen se queda en modo Imagen", "Ein Bild bleibt im Modus Bild", "Une image reste en mode Image"]),
    ("Immagini e forme vettoriali insieme: la modalità resta com'è", ["Pictures and vectors together: the mode stays as it is", "Imágenes y formas vectoriales juntas: el modo se queda como está", "Bilder und Vektorformen zusammen: der Modus bleibt, wie er ist", "Images et formes vectorielles ensemble : le mode reste tel quel"]),
    ("Vel./Pot. (mm/min / %)", ["Spd (mm/min) / Pwr (%)", "Vel. (mm/min) / Pot. (%)", "Geschw. (mm/min) / Leist. (%)", "Vit. (mm/min) / Puis. (%)"]),
    ("Risultato", ["Output", "Salida", "Ausgabe", "Sortie"]),
    ("Mostra", ["Show", "Mostrar", "Anzeigen", "Afficher"]),
    ("Aria", ["Air", "Aire", "Luft", "Air"]),
    ("Disegna o importa qualcosa:\ni livelli compaiono qui.", ["Draw or import something:\nlayers appear here.", "Dibuja o importa algo:\nlas capas aparecen aquí.", "Zeichne oder importiere etwas:\nEbenen erscheinen hier.", "Dessinez ou importez quelque chose :\nles calques apparaissent ici."]),
    ("Sposta su il livello selezionato", ["Move selected layer up", "Subir la capa seleccionada", "Ausgewählte Ebene nach oben", "Monter le calque sélectionné"]),
    ("Sposta giù il livello selezionato", ["Move selected layer down", "Bajar la capa seleccionada", "Ausgewählte Ebene nach unten", "Descendre le calque sélectionné"]),
    ("Elimina il livello selezionato e il suo contenuto", ["Delete selected layer and all content", "Eliminar la capa seleccionada y su contenido", "Ausgewählte Ebene samt Inhalt löschen", "Supprimer le calque sélectionné et son contenu"]),
    ("Modifica impostazioni di taglio", ["Edit cut settings", "Editar ajustes de corte", "Schnitteinstellungen bearbeiten", "Modifier les réglages de découpe"]),
    ("Colore livello", ["Layer Color", "Color de capa", "Ebenenfarbe", "Couleur du calque"]),
    ("Velocità (mm/min)", ["Speed (mm/min)", "Velocidad (mm/min)", "Geschwindigkeit (mm/min)", "Vitesse (mm/min)"]),
    ("Numero passaggi", ["Number of Passes", "Número de pasadas", "Anzahl Durchgänge", "Nombre de passes"]),
    ("Potenza massima (%)", ["Max Power (%)", "Potencia máx. (%)", "Max. Leistung (%)", "Puissance max. (%)"]),
    ("Intervallo (mm)", ["Interval (mm)", "Intervalo (mm)", "Intervall (mm)", "Intervalle (mm)"]),
    ("Potenza min. (%)", ["Min Power (%)", "Potencia mín. (%)", "Min. Leistung (%)", "Puissance min. (%)"]),
    ("Altre impostazioni…", ["More settings…", "Más ajustes…", "Weitere Einstellungen…", "Plus de réglages…"]),
    // laser tab
    ("Avvia", ["Start", "Iniciar", "Start", "Démarrer"]),
    ("Ferma", ["Stop", "Detener", "Stopp", "Arrêter"]),
    ("Salva G-code", ["Save G-code", "Guardar G-code", "G-Code speichern", "Enregistrer le G-code"]),
    ("Esegui G-code", ["Run G-code", "Ejecutar G-code", "G-Code ausführen", "Exécuter le G-code"]),
    ("Home", ["Home", "Inicio", "Referenzfahrt", "Origine machine"]),
    ("Vai all'origine", ["Go to Origin", "Ir al origen", "Zum Ursprung", "Aller à l'origine"]),
    ("Invio {} / {} righe", ["Sending {} / {} lines", "Enviando {} / {} líneas", "Sende {} / {} Zeilen", "Envoi {} / {} lignes"]),
    ("Inizia da:", ["Start From:", "Iniciar desde:", "Starten von:", "Démarrer depuis :"]),
    ("Origine lavoro", ["Job Origin", "Origen del trabajo", "Auftragsursprung", "Origine du travail"]),
    ("Taglia la grafica selezionata", ["Cut Selected Graphics", "Cortar los gráficos seleccionados", "Ausgewählte Grafiken schneiden", "Découper les graphiques sélectionnés"]),
    ("Ottimizza il percorso (interni prima, percorso più breve)", ["Optimize path (inner shapes first, shortest travel)", "Optimizar la ruta (interiores primero, recorrido más corto)", "Pfad optimieren (innere zuerst, kürzester Weg)", "Optimiser le trajet (intérieurs d'abord, trajet le plus court)"]),
    ("Periferiche", ["Devices", "Dispositivos", "Geräte", "Périphériques"]),
    ("(nessuna porta)", ["(no port)", "(sin puerto)", "(kein Anschluss)", "(aucun port)"]),
    ("Cerca di nuovo le porte", ["Rescan ports", "Volver a buscar puertos", "Anschlüsse neu suchen", "Rechercher les ports"]),
    ("Scollega", ["Disconnect", "Desconectar", "Trennen", "Déconnecter"]),
    ("Collega", ["Connect", "Conectar", "Verbinden", "Connecter"]),
    ("Dispositivo: {} ({} × {} mm) — stato: {}", ["Device: {} ({} × {} mm) — state: {}", "Dispositivo: {} ({} × {} mm) — estado: {}", "Gerät: {} ({} × {} mm) — Status: {}", "Appareil : {} ({} × {} mm) — état : {}"]),
    // move tab
    ("Distanza", ["Distance", "Distancia", "Abstand", "Distance"]),
    ("Velocità", ["Speed", "Velocidad", "Geschwindigkeit", "Vitesse"]),
    ("Leggi posizione", ["Get Position", "Leer posición", "Position abfragen", "Lire la position"]),
    ("Imposta origine", ["Set Origin", "Fijar origen", "Ursprung setzen", "Définir l'origine"]),
    ("Posizione testa: X {}  Y {}", ["Head position: X {}  Y {}", "Posición del cabezal: X {}  Y {}", "Kopfposition: X {}  Y {}", "Position de la tête : X {}  Y {}"]),
    // console
    ("Comando G-code…", ["G-code command…", "Comando G-code…", "G-Code-Befehl…", "Commande G-code…"]),
    ("$X sblocca", ["$X unlock", "$X desbloquear", "$X entsperren", "$X déverrouiller"]),
    ("$I info", ["$I info", "$I info", "$I Info", "$I infos"]),
    ("? stato", ["? status", "? estado", "? Status", "? état"]),
    // shape tab
    ("Nessuna forma selezionata.", ["No shape selected.", "Ninguna forma seleccionada.", "Keine Form ausgewählt.", "Aucune forme sélectionnée."]),
    ("Più forme selezionate.", ["Several shapes selected.", "Varias formas seleccionadas.", "Mehrere Formen ausgewählt.", "Plusieurs formes sélectionnées."]),
    ("Tipo", ["Type", "Tipo", "Typ", "Type"]),
    ("Percorso", ["Path", "Trazado", "Pfad", "Tracé"]),
    ("Raggio angoli", ["Corner radius", "Radio de esquinas", "Eckenradius", "Rayon des coins"]),
    ("Pixel", ["Pixels", "Píxeles", "Pixel", "Pixels"]),
    ("Sotto-percorsi", ["Sub-paths", "Subtrazados", "Teilpfade", "Sous-tracés"]),
    // cut settings editor
    ("Editor impostazioni di taglio — {}", ["Cut Settings Editor — {}", "Editor de ajustes de corte — {}", "Schnitteinstellungen — {}", "Éditeur de réglages de découpe — {}"]),
    ("Nome", ["Name", "Nombre", "Name", "Nom"]),
    ("Opzioni", ["Options", "Opciones", "Optionen", "Options"]),
    ("Emissione", ["Output", "Salida", "Ausgabe", "Sortie"]),
    ("= {} linee per pollice", ["= {} lines per inch", "= {} líneas por pulgada", "= {} Linien pro Zoll", "= {} lignes par pouce"]),
    ("Angolo di scansione (°)", ["Scan Angle (°)", "Ángulo de escaneo (°)", "Scanwinkel (°)", "Angle de balayage (°)"]),
    ("Scansione", ["Scanning", "Escaneo", "Scannen", "Balayage"]),
    ("Bidirezionale", ["Bi-directional", "Bidireccional", "Bidirektional", "Bidirectionnel"]),
    ("Tratteggio incrociato", ["Cross-Hatch", "Rayado cruzado", "Kreuzschraffur", "Hachures croisées"]),
    ("Overscan", ["Overscan", "Overscan", "Overscan", "Overscan"]),
    (" % della velocità", [" % of speed", " % de la velocidad", " % der Geschwindigkeit", " % de la vitesse"]),
    ("Modalità immagine", ["Image Mode", "Modo de imagen", "Bildmodus", "Mode image"]),
    ("Editor impostazioni di taglio", ["Cut Settings Editor", "Editor de ajustes de corte", "Schnitteinstellungen", "Éditeur de réglages de découpe"]),
    ("Potenza max (%)", ["Max power (%)", "Potencia máx. (%)", "Max. Leistung (%)", "Puissance max. (%)"]),
    ("Assistenza aria", ["Air assist", "Asistencia de aire", "Luftunterstützung", "Assistance d'air"]),
    ("Scansione bidirezionale", ["Bi-directional scan", "Escaneo bidireccional", "Bidirektionaler Scan", "Balayage bidirectionnel"]),
    ("DPI", ["DPI", "DPI", "DPI", "DPI"]),
    ("Correzione larghezza punto", ["Dot width correction", "Corrección del ancho de punto", "Punktbreitenkorrektur", "Correction de largeur de point"]),
    ("Passaggio diretto", ["Pass-through", "Paso directo", "Durchreichen", "Passage direct"]),
    ("Celle per pollice", ["Cells per inch", "Celdas por pulgada", "Zellen pro Zoll", "Cellules par pouce"]),
    ("Angolo di mezzitoni", ["Halftone angle", "Ángulo de semitonos", "Rasterwinkel", "Angle de demi-teinte"]),
    ("Esempio di dithering", ["Dithering example", "Ejemplo de tramado", "Rasterbeispiel", "Exemple de tramage"]),
    ("Ordinato", ["Ordered", "Ordenado", "Geordnet", "Ordonné"]),
    ("Atkinson", ["Atkinson", "Atkinson", "Atkinson", "Atkinson"]),
    ("Dithering", ["Dither", "Tramado", "Dithering", "Tramage"]),
    ("Stucki", ["Stucki", "Stucki", "Stucki", "Stucki"]),
    ("Jarvis", ["Jarvis", "Jarvis", "Jarvis", "Jarvis"]),
    ("Carta di giornale", ["Newsprint", "Papel de periódico", "Zeitungspapier", "Papier journal"]),
    ("Mezzitoni", ["Halftone", "Semitonos", "Halbton", "Demi-teinte"]),
    ("Schizzo", ["Sketch", "Boceto", "Skizze", "Esquisse"]),
    ("Dimensione dei punti in modalità Mezzitoni", ["Dot size for Halftone mode", "Tamaño de punto en modo Semitonos", "Punktgröße im Halbtonmodus", "Taille des points en mode Demi-teinte"]),
    ("Rotazione dei punti in modalità Mezzitoni", ["Dot rotation for Halftone mode", "Rotación de puntos en modo Semitonos", "Punktdrehung im Halbtonmodus", "Rotation des points en mode Demi-teinte"]),
    ("Soglia: ogni punto è acceso o spento. Adatto a loghi e disegni già in bianco e nero.", ["Threshold: each dot is on or off. Suited to logos and art that is already black and white.", "Umbral: cada punto está encendido o apagado. Sirve para logotipos y dibujos ya en blanco y negro.", "Schwelle: jeder Punkt ist an oder aus. Für Logos und schon schwarzweiße Zeichnungen.", "Seuil : chaque point est allumé ou éteint. Pour les logos et les dessins déjà en noir et blanc."]),
    ("Ordinato: motivo a matrice regolare. Veloce, con un reticolo visibile, adatto a immagini semplici.", ["Ordered: a regular matrix pattern. Fast, with a visible screen, suited to simple pictures.", "Ordenado: un patrón de matriz regular. Rápido, con una trama visible, para imágenes simples.", "Geordnet: ein regelmäßiges Matrixmuster. Schnell, mit sichtbarem Raster, für einfache Bilder.", "Ordonné : un motif de matrice régulier. Rapide, avec une trame visible, pour les images simples."]),
    ("Atkinson: diffonde solo parte dell'errore. Conserva i chiari e gli scuri, utile per immagini contrastate.", ["Atkinson: spreads only part of the error. Keeps lights and darks, useful for high-contrast pictures.", "Atkinson: difunde solo parte del error. Conserva claros y oscuros, útil para imágenes contrastadas.", "Atkinson: verteilt nur einen Teil des Fehlers. Erhält Hell und Dunkel, nützlich für kontrastreiche Bilder.", "Atkinson : ne diffuse qu'une partie de l'erreur. Garde les clairs et les foncés, utile pour les images contrastées."]),
    ("Dithering: Floyd-Steinberg. Un buon equilibrio tra velocità e dettaglio per la maggior parte delle immagini.", ["Dither: Floyd-Steinberg. A good balance of speed and detail for most pictures.", "Tramado: Floyd-Steinberg. Un buen equilibrio entre velocidad y detalle para la mayoría de las imágenes.", "Dithering: Floyd-Steinberg. Eine gute Balance aus Tempo und Detail für die meisten Bilder.", "Tramage : Floyd-Steinberg. Un bon équilibre entre vitesse et détail pour la plupart des images."]),
    ("Stucki: Dithering di alta qualità. Leggermente più veloce di Jarvis, un'ottima scelta per ombreggiature uniformi o immagini fotografiche.", ["Stucki: high-quality dithering. A little faster than Jarvis, a strong choice for smooth shading or photographs.", "Stucki: tramado de alta calidad. Un poco más rápido que Jarvis, una buena elección para sombras suaves o fotografías.", "Stucki: hochwertiges Dithering. Etwas schneller als Jarvis, gut für weiche Schattierungen oder Fotos.", "Stucki : tramage de haute qualité. Un peu plus rapide que Jarvis, un bon choix pour les ombres douces ou les photos."]),
    ("Jarvis: la diffusione più morbida. Più lenta di Stucki, ottima per fotografie con molti toni vicini.", ["Jarvis: the softest diffusion. Slower than Stucki, strong for photographs with many close tones.", "Jarvis: la difusión más suave. Más lenta que Stucki, buena para fotografías con muchos tonos cercanos.", "Jarvis: die weichste Verteilung. Langsamer als Stucki, gut für Fotos mit vielen nahen Tönen.", "Jarvis : la diffusion la plus douce. Plus lente que Stucki, bonne pour les photos aux tons proches."]),
    ("Carta di giornale: punti raggruppati come la stampa dei quotidiani. Dà alle foto un aspetto stampato.", ["Newsprint: clustered dots like a newspaper. Gives photos a printed look.", "Papel de periódico: puntos agrupados como un diario. Da a las fotos un aspecto impreso.", "Zeitungspapier: gruppierte Punkte wie eine Zeitung. Gibt Fotos einen gedruckten Look.", "Papier journal : points groupés comme un journal. Donne aux photos un aspect imprimé."]),
    ("Mezzitoni: punti di dimensione variabile, ruotati dell'angolo di mezzitoni. La dimensione delle celle segue le celle per pollice.", ["Halftone: dots of varying size, turned by the halftone angle. Cell size follows cells per inch.", "Semitonos: puntos de tamaño variable, girados por el ángulo de semitonos. El tamaño de celda sigue las celdas por pulgada.", "Halbton: Punkte verschiedener Größe, gedreht um den Rasterwinkel. Die Zellengröße folgt den Zellen pro Zoll.", "Demi-teinte : points de taille variable, tournés selon l'angle. La taille des cellules suit les cellules par pouce."]),
    ("Schizzo: tiene i contorni e lascia il resto vuoto, come un disegno a matita.", ["Sketch: keeps the outlines and leaves the rest empty, like a pencil drawing.", "Boceto: conserva los contornos y deja el resto vacío, como un dibujo a lápiz.", "Skizze: behält die Konturen und lässt den Rest leer, wie eine Bleistiftzeichnung.", "Esquisse : garde les contours et laisse le reste vide, comme un dessin au crayon."]),
    ("Scala di grigi: la potenza segue la luminosità, senza puntini. Serve un controller che regoli la potenza lungo la linea.", ["Grayscale: power follows brightness, with no dots. Needs a controller that can vary power along the line.", "Escala de grises: la potencia sigue el brillo, sin puntos. Hace falta un controlador que varíe la potencia en la línea.", "Graustufen: die Leistung folgt der Helligkeit, ohne Punkte. Der Controller muss die Leistung entlang der Linie ändern.", "Niveaux de gris : la puissance suit la luminosité, sans points. Il faut un contrôleur qui varie la puissance le long de la ligne."]),
    ("Pass-through: l'immagine va al laser con la potenza che segue i grigi, senza il motivo della modalità scelta.", ["Pass-through: the picture goes to the laser with power following the greys, without the chosen mode's pattern.", "Pass-through: la imagen va al láser con la potencia siguiendo los grises, sin el patrón del modo elegido.", "Pass-through: das Bild geht mit der Helligkeit als Leistung zum Laser, ohne das Muster des gewählten Modus.", "Pass-through : l'image part au laser avec une puissance qui suit les gris, sans le motif du mode choisi."]),
    ("Negativo", ["Negative", "Negativo", "Negativ", "Négatif"]),
    ("Inverti l'immagine", ["Invert the image", "Invertir la imagen", "Bild invertieren", "Inverser l'image"]),
    ("Comune", ["Common", "Común", "Allgemein", "Commun"]),
    ("Avanzate", ["Advanced", "Avanzado", "Erweitert", "Avancé"]),
    ("Offset kerf (mm)", ["Kerf offset (mm)", "Compensación de corte (mm)", "Schnittfugen-Versatz (mm)", "Décalage de saignée (mm)"]),
    ("Modalità perforazione", ["Perforation mode", "Modo perforado", "Perforationsmodus", "Mode perforation"]),
    ("Taglio", ["Cut", "Corte", "Schnitt", "Coupe"]),
    ("Salta", ["Skip", "Saltar", "Überspringen", "Saut"]),
    ("Linguette / Ponti", ["Tabs / Bridges", "Pestañas / Puentes", "Haltestege / Brücken", "Attaches / Ponts"]),
    ("Generazione", ["Generation", "Generación", "Erzeugung", "Génération"]),
    ("Automatica", ["Automatic", "Automática", "Automatisch", "Automatique"]),
    ("Manuale", ["Manual", "Manual", "Manuell", "Manuelle"]),
    ("Dimensione linguetta (mm)", ["Tab size (mm)", "Tamaño de pestaña (mm)", "Steggröße (mm)", "Taille d'attache (mm)"]),
    ("Spaziatura uniforme (mm)", ["Even spacing (mm)", "Espaciado uniforme (mm)", "Gleichmäßiger Abstand (mm)", "Espacement régulier (mm)"]),
    ("Linguette per forma", ["Tabs per shape", "Pestañas por forma", "Stege pro Form", "Attaches par forme"]),
    ("Limita linguette max", ["Limit max tabs", "Limitar pestañas máx.", "Max. Stege begrenzen", "Limiter le nombre max."]),
    ("Potenza taglio linguette (%)", ["Tab cut power (%)", "Potencia de corte en pestañas (%)", "Stegschnittleistung (%)", "Puissance sur attaches (%)"]),
    ("Cancella linguette", ["Clear tabs", "Borrar pestañas", "Stege löschen", "Effacer les attaches"]),
    ("Ignora forme interne", ["Skip inner shapes", "Omitir formas internas", "Innere Formen überspringen", "Ignorer les formes intérieures"]),
    ("Linguette", ["Tabs", "Pestañas", "Stege", "Attaches"]),
    ("Sì", ["Yes", "Sí", "Ja", "Oui"]),
    ("No", ["No", "No", "Nein", "Non"]),
    ("Linguetta aggiunta", ["Tab added", "Pestaña añadida", "Steg hinzugefügt", "Attache ajoutée"]),
    ("Linguetta rimossa", ["Tab removed", "Pestaña eliminada", "Steg entfernt", "Attache supprimée"]),
    ("Min linguette", ["Min tabs", "Pestañas mín.", "Min. Stege", "Attaches min."]),
    ("Numero linguette", ["Tab count", "Número de pestañas", "Anzahl Stege", "Nombre d'attaches"]),
    ("(spento)", ["(off)", "(apagado)", "(aus)", "(désactivé)"]),
    ("Verso l'esterno", ["Outward", "Hacia fuera", "Nach außen", "Vers l'extérieur"]),
    ("Verso l'interno", ["Inward", "Hacia dentro", "Nach innen", "Vers l'intérieur"]),
    ("Linguette posizionate: {}", ["Tabs placed: {}", "Pestañas colocadas: {}", "Gesetzte Stege: {}", "Attaches placées : {}"]),
    ("Posiziona sul disegno", ["Place on drawing", "Colocar en el dibujo", "Auf Zeichnung setzen", "Placer sur le dessin"]),
    ("Strumento Linguette: clic sul contorno per aggiungere, trascina per spostare, Ctrl/Cmd-clic o doppio clic per togliere.", ["Tabs tool: click an outline to add, drag to move, Ctrl/Cmd-click or double-click to remove.", "Herramienta Pestañas: clic en el contorno para añadir, arrastra para mover, Ctrl/Cmd-clic o doble clic para quitar.", "Steg-Werkzeug: Kontur anklicken zum Hinzufügen, ziehen zum Verschieben, Strg/Cmd-Klick oder Doppelklick zum Entfernen.", "Outil Attaches : clic sur le contour pour ajouter, glisser pour déplacer, Ctrl/Cmd-clic ou double-clic pour retirer."]),
    ("Linguette automatiche", ["Automatic tabs", "Pestañas automáticas", "Automatische Stege", "Attaches automatiques"]),
    ("Passando alle linguette automatiche verranno eliminate le linguette manuali. Continuare?", ["Switching to automatic tabs will delete the manual tabs. Continue?", "Al pasar a pestañas automáticas se eliminarán las manuales. ¿Continuar?", "Beim Wechsel zu automatischen Stegen werden die manuellen gelöscht. Fortfahren?", "Passer aux attaches automatiques supprimera les attaches manuelles. Continuer ?"]),
    ("Sovrataglio (mm)", ["Overcut (mm)", "Sobrecorte (mm)", "Überschnitt (mm)", "Surcoupe (mm)"]),
    ("Aggiungi lead-in", ["Add lead-in", "Añadir entrada", "Einlauf hinzufügen", "Ajouter une entrée"]),
    ("Aggiungi lead-out", ["Add lead-out", "Añadir salida", "Auslauf hinzufügen", "Ajouter une sortie"]),
    ("Lunghezza", ["Length", "Longitud", "Länge", "Longueur"]),
    ("Angolo", ["Angle", "Ángulo", "Winkel", "Angle"]),
    ("Stile Lead In/Out", ["Lead in/out style", "Estilo de entrada/salida", "Ein-/Auslauf-Stil", "Style d'entrée/sortie"]),
    ("Arco", ["Arc", "Arco", "Bogen", "Arc"]),
    ("Resetta a predefinito", ["Reset to default", "Restablecer predeterminado", "Auf Standard zurücksetzen", "Rétablir par défaut"]),
    ("Rendi predefinito", ["Make default", "Hacer predeterminado", "Als Standard", "Définir par défaut"]),
    ("Rendi predefinito per tutti", ["Make default for all", "Predeterminado para todas", "Standard für alle", "Par défaut pour toutes"]),
    ("Impostazioni salvate come predefinite per questo livello", ["Settings saved as this layer's default", "Ajustes guardados como predeterminados de esta capa", "Einstellungen als Standard dieser Ebene gespeichert", "Réglages enregistrés par défaut pour ce calque"]),
    ("Impostazioni salvate come predefinite per tutti i livelli", ["Settings saved as default for every layer", "Ajustes guardados como predeterminados de todas las capas", "Einstellungen als Standard aller Ebenen gespeichert", "Réglages enregistrés par défaut pour tous les calques"]),
    ("Ripristina valori predefiniti", ["Reset to defaults", "Restablecer valores predeterminados", "Auf Standard zurücksetzen", "Rétablir les valeurs par défaut"]),
    // device settings
    ("Larghezza area (mm)", ["Work area width (mm)", "Ancho del área (mm)", "Arbeitsbreite (mm)", "Largeur de la zone (mm)"]),
    ("Altezza area (mm)", ["Work area height (mm)", "Alto del área (mm)", "Arbeitshöhe (mm)", "Hauteur de la zone (mm)"]),
    ("Anteriore sinistra", ["Front left", "Delantera izquierda", "Vorne links", "Avant gauche"]),
    ("Posteriore sinistra", ["Rear left", "Trasera izquierda", "Hinten links", "Arrière gauche"]),
    ("Anteriore destra", ["Front right", "Delantera derecha", "Vorne rechts", "Avant droite"]),
    ("Posteriore destra", ["Rear right", "Trasera derecha", "Hinten rechts", "Arrière droite"]),
    ("Origine macchina", ["Machine origin", "Origen de la máquina", "Maschinenursprung", "Origine de la machine"]),
    ("Valore S massimo ($30)", ["S-value max ($30)", "Valor S máximo ($30)", "Max. S-Wert ($30)", "Valeur S max ($30)"]),
    ("Inquadra con laser acceso", ["Frame with laser on", "Encuadrar con láser encendido", "Rahmen mit Laser an", "Cadrer avec laser allumé"]),
    ("Raggio continuo all'1%", ["Continuous beam at 1%", "Haz continuo al 1%", "Dauerstrahl mit 1%", "Faisceau continu à 1 %"]),
    ("Potenza dinamica", ["Dynamic power", "Potencia dinámica", "Dynamische Leistung", "Puissance dynamique"]),
    ("M4 (spenta: M3 potenza costante)", ["M4 (off: M3 constant power)", "M4 (apagado: M3 potencia constante)", "M4 (aus: M3 konstante Leistung)", "M4 (désactivé : M3 puissance constante)"]),
    ("Velocità rapidi (mm/s)", ["Rapid speed (mm/s)", "Velocidad de rápidos (mm/s)", "Eilganggeschwindigkeit (mm/s)", "Vitesse rapide (mm/s)"]),
    ("Accelerazione (mm/s²)", ["Acceleration (mm/s²)", "Aceleración (mm/s²)", "Beschleunigung (mm/s²)", "Accélération (mm/s²)"]),
    ("Baud", ["Baud", "Baudios", "Baud", "Bauds"]),
    // about and preview
    ("Software libero per progettare e controllare laser.", ["Free software to design for and control lasers.", "Software libre para diseñar y controlar láseres.", "Freie Software zum Entwerfen und Steuern von Lasern.", "Logiciel libre pour concevoir et piloter des lasers."]),
    ("Licenza open source Apache 2.0: libero da usare, copiare e modificare. Nessuna prova a tempo, nessuna attivazione.", ["Open-source Apache 2.0 licence: free to use, copy and modify. No trial period, no activation.", "Licencia de código abierto Apache 2.0: libre para usar, copiar y modificar. Sin periodo de prueba, sin activación.", "Open-Source-Lizenz Apache 2.0: frei nutzbar, kopierbar und veränderbar. Keine Testphase, keine Aktivierung.", "Licence open source Apache 2.0 : libre d'utiliser, copier et modifier. Aucune période d'essai, aucune activation."]),
    ("Controller supportati: GRBL (G-code via porta seriale).", ["Supported controllers: GRBL (G-code over serial port).", "Controladores compatibles: GRBL (G-code por puerto serie).", "Unterstützte Steuerungen: GRBL (G-Code über seriellen Anschluss).", "Contrôleurs pris en charge : GRBL (G-code via port série)."]),
    ("Software libero per laser, licenza Apache 2.0. Nessuna attivazione richiesta.", ["Free laser software, Apache 2.0 licence. No activation required.", "Software libre para láser, licencia Apache 2.0. No requiere activación.", "Freie Lasersoftware, Apache-2.0-Lizenz. Keine Aktivierung nötig.", "Logiciel laser libre, licence Apache 2.0. Aucune activation requise."]),
    ("Tempo stimato: {}", ["Estimated time: {}", "Tiempo estimado: {}", "Geschätzte Zeit: {}", "Durée estimée : {}"]),
    ("Taglio: {} mm", ["Cutting: {} mm", "Corte: {} mm", "Schnitt: {} mm", "Découpe : {} mm"]),
    ("{} movimenti · {} righe G-code", ["{} moves · {} G-code lines", "{} movimientos · {} líneas de G-code", "{} Bewegungen · {} G-Code-Zeilen", "{} mouvements · {} lignes de G-code"]),
    ("Avanzamento", ["Progress", "Progreso", "Fortschritt", "Progression"]),
    ("Niente da incidere: aggiungi forme su un livello con Emissione attiva.", ["Nothing to burn: add shapes on a layer with Output on.", "Nada que grabar: añade formas en una capa con Salida activa.", "Nichts zu lasern: Formen auf einer Ebene mit aktiver Ausgabe hinzufügen.", "Rien à graver : ajoutez des formes sur un calque avec Sortie activée."]),
    ("Chiudi", ["Close", "Cerrar", "Schließen", "Fermer"]),
    ("Importazione non riuscita", ["Import failed", "Importación fallida", "Import fehlgeschlagen", "Échec de l'importation"]),
    ("Importazione", ["Import", "Importación", "Import", "Importation"]),
    ("Il file EPS è danneggiato.", ["The EPS file is damaged.", "El archivo EPS está dañado.", "Die EPS-Datei ist beschädigt.", "Le fichier EPS est endommagé."]),
    ("I file CorelDRAW (.cdr) non si possono leggere direttamente. In CorelDRAW usa File › Esporta e scegli SVG, PDF, DXF o EPS, poi importa quel file.", ["CorelDRAW files (.cdr) can't be read directly. In CorelDRAW use File › Export and choose SVG, PDF, DXF or EPS, then import that file.", "Los archivos de CorelDRAW (.cdr) no se pueden leer directamente. En CorelDRAW usa Archivo › Exportar y elige SVG, PDF, DXF o EPS, y luego importa ese archivo.", "CorelDRAW-Dateien (.cdr) können nicht direkt gelesen werden. In CorelDRAW Datei › Exportieren wählen, SVG, PDF, DXF oder EPS nehmen und diese Datei importieren.", "Les fichiers CorelDRAW (.cdr) ne peuvent pas être lus directement. Dans CorelDRAW, utilisez Fichier › Exporter et choisissez SVG, PDF, DXF ou EPS, puis importez ce fichier."]),
    ("Importazione di {}…", ["Importing {}…", "Importando {}…", "{} wird importiert…", "Importation de {}…"]),
    ("Importazione annullata: {}", ["Import cancelled: {}", "Importación cancelada: {}", "Import abgebrochen: {}", "Importation annulée : {}"]),
    ("Il file è su iCloud e non ancora su questo Mac: si attende che venga scaricato. Se non arriva, controlla la connessione o aprilo una volta nel Finder.", ["The file is in iCloud and not yet on this Mac: waiting for it to download. If it doesn't arrive, check the connection or open it once in the Finder.", "El archivo está en iCloud y aún no en este Mac: se espera a que se descargue. Si no llega, revisa la conexión o ábrelo una vez en el Finder.", "Die Datei liegt in iCloud und noch nicht auf diesem Mac: Es wird auf den Download gewartet. Falls sie nicht ankommt, prüfe die Verbindung oder öffne sie einmal im Finder.", "Le fichier est sur iCloud et pas encore sur ce Mac : attente du téléchargement. S'il n'arrive pas, vérifiez la connexion ou ouvrez-le une fois dans le Finder."]),
    ("{} s", ["{} s", "{} s", "{} s", "{} s"]),
    ("Aggiornamenti…", ["Updates…", "Actualizaciones…", "Aktualisierungen…", "Mises à jour…"]),
    ("Aggiornamenti", ["Updates", "Actualizaciones", "Aktualisierungen", "Mises à jour"]),
    ("Versione installata:", ["Installed version:", "Versión instalada:", "Installierte Version:", "Version installée :"]),
    ("Controllo su GitHub…", ["Checking GitHub…", "Comprobando en GitHub…", "Prüfe GitHub…", "Vérification sur GitHub…"]),
    ("La tua versione è aggiornata.", ["Your version is up to date.", "Tu versión está actualizada.", "Deine Version ist aktuell.", "Votre version est à jour."]),
    ("Non ci sono ancora versioni pubblicate su GitHub.", ["No versions have been published on GitHub yet.", "Aún no hay versiones publicadas en GitHub.", "Auf GitHub wurden noch keine Versionen veröffentlicht.", "Aucune version n'a encore été publiée sur GitHub."]),
    ("Impossibile controllare gli aggiornamenti. Verifica la connessione a internet.", ["Couldn't check for updates. Check your internet connection.", "No se pudieron comprobar las actualizaciones. Revisa la conexión a internet.", "Aktualisierungen konnten nicht geprüft werden. Prüfe die Internetverbindung.", "Impossible de vérifier les mises à jour. Vérifiez la connexion internet."]),
    ("È disponibile una nuova versione ({}).", ["A newer version ({}) is available.", "Hay una versión nueva ({}).", "Eine neuere Version ({}) ist verfügbar.", "Une nouvelle version ({}) est disponible."]),
    ("È una versione beta: prova sempre l'anteprima prima di usare il laser.", ["This is a beta: always check the preview before running the laser.", "Es una versión beta: revisa siempre la vista previa antes de usar el láser.", "Dies ist eine Beta: Prüfe immer die Vorschau, bevor du den Laser startest.", "C'est une version bêta : vérifiez toujours l'aperçu avant d'utiliser le laser."]),
    ("Scarica", ["Download", "Descargar", "Herunterladen", "Télécharger"]),
    ("Scarica e installa", ["Download and install", "Descargar e instalar", "Herunterladen und installieren", "Télécharger et installer"]),
    ("Questa copia non può aggiornarsi da sola (cartella protetta o versione di sviluppo): scarica il pacchetto e sostituiscilo a mano.", ["This copy can't update itself (protected folder or development build): download the package and replace it by hand.", "Esta copia no puede actualizarse sola (carpeta protegida o versión de desarrollo): descarga el paquete y sustitúyelo a mano.", "Diese Kopie kann sich nicht selbst aktualisieren (geschützter Ordner oder Entwicklungsversion): Paket herunterladen und von Hand ersetzen.", "Cette copie ne peut pas se mettre à jour seule (dossier protégé ou version de développement) : téléchargez le paquet et remplacez-le à la main."]),
    ("Questa versione non ha ancora un pacchetto per il tuo sistema.", ["This version has no package for your system yet.", "Esta versión aún no tiene paquete para tu sistema.", "Für dein System gibt es noch kein Paket dieser Version.", "Cette version n'a pas encore de paquet pour votre système."]),
    ("Download di RayEtch {}…", ["Downloading RayEtch {}…", "Descargando RayEtch {}…", "RayEtch {} wird heruntergeladen…", "Téléchargement de RayEtch {}…"]),
    ("Installazione di RayEtch {}…", ["Installing RayEtch {}…", "Instalando RayEtch {}…", "RayEtch {} wird installiert…", "Installation de RayEtch {}…"]),
    ("RayEtch {} è installato.", ["RayEtch {} is installed.", "RayEtch {} está instalado.", "RayEtch {} ist installiert.", "RayEtch {} est installé."]),
    ("Riavvia per usare la nuova versione. Se ci sono modifiche non salvate, RayEtch te lo chiede prima.", ["Restart to use the new version. If there are unsaved changes, RayEtch asks first.", "Reinicia para usar la nueva versión. Si hay cambios sin guardar, RayEtch te lo pregunta antes.", "Starte neu, um die neue Version zu nutzen. Bei ungespeicherten Änderungen fragt RayEtch zuerst.", "Redémarrez pour utiliser la nouvelle version. S'il y a des modifications non enregistrées, RayEtch vous le demande d'abord."]),
    ("Riavvia ora", ["Restart now", "Reiniciar ahora", "Jetzt neu starten", "Redémarrer maintenant"]),
    ("Più tardi", ["Later", "Más tarde", "Später", "Plus tard"]),
    ("L'aggiornamento non è riuscito: la versione installata non è stata toccata.", ["The update failed: the installed version was left as it was.", "La actualización falló: la versión instalada no se ha tocado.", "Die Aktualisierung ist fehlgeschlagen: Die installierte Version bleibt unverändert.", "La mise à jour a échoué : la version installée n'a pas été modifiée."]),
    ("Riprova", ["Try again", "Reintentar", "Erneut versuchen", "Réessayer"]),
    ("Verrà installata in {} e aperta da lì.", ["It will be installed in {} and opened from there.", "Se instalará en {} y se abrirá desde allí.", "Sie wird in {} installiert und von dort geöffnet.", "Elle sera installée dans {} et ouverte depuis là."]),
    ("La cartella è protetta: il sistema ti chiederà la password di amministratore.", ["The folder is protected: the system will ask for the administrator password.", "La carpeta está protegida: el sistema te pedirá la contraseña de administrador.", "Der Ordner ist geschützt: Das System fragt nach dem Administratorkennwort.", "Le dossier est protégé : le système demandera le mot de passe administrateur."]),
    ("Apri la pagina della versione", ["Open the release page", "Abrir la página de la versión", "Versionsseite öffnen", "Ouvrir la page de la version"]),
    ("Controlla di nuovo", ["Check again", "Comprobar de nuevo", "Erneut prüfen", "Vérifier à nouveau"]),
    ("Tutte le versioni", ["All versions", "Todas las versiones", "Alle Versionen", "Toutes les versions"]),
    ("Controlla gli aggiornamenti una volta al giorno", ["Check for updates once a day", "Buscar actualizaciones una vez al día", "Einmal täglich nach Aktualisierungen suchen", "Vérifier les mises à jour une fois par jour"]),
    ("Ripristina", ["Restore", "Restaurar", "Wiederherstellen", "Restaurer"]),
    ("Ingrandisci finestra", ["Maximize", "Maximizar", "Maximieren", "Agrandir"]),
    ("OK", ["OK", "Aceptar", "OK", "OK"]),
    // measure tool
    ("Misura", ["Measure", "Medir", "Messen", "Mesurer"]),
    ("Misurazione", ["Measurement", "Medición", "Messung", "Mesure"]),
    ("Nodi:", ["Nodes:", "Nodos:", "Knoten:", "Nœuds :"]),
    ("Linee:", ["Lines:", "Líneas:", "Linien:", "Lignes :"]),
    ("Curve:", ["Curves:", "Curvas:", "Kurven:", "Courbes :"]),
    ("Lunghezza del perimetro:", ["Perimeter length:", "Longitud del perímetro:", "Umfang:", "Longueur du périmètre :"]),
    ("Chiuso/Aperto:", ["Closed/Open:", "Cerrado/Abierto:", "Geschlossen/Offen:", "Fermé/Ouvert :"]),
    ("Chiuso", ["Closed", "Cerrado", "Geschlossen", "Fermé"]),
    ("Aperto", ["Open", "Abierto", "Offen", "Ouvert"]),
    ("Area:", ["Area:", "Área:", "Fläche:", "Surface :"]),
    ("Lunghezza del segmento:", ["Segment length:", "Longitud del segmento:", "Segmentlänge:", "Longueur du segment :"]),
    ("Punto iniziale:", ["Start point:", "Punto inicial:", "Startpunkt:", "Point de départ :"]),
    ("Punto finale:", ["End point:", "Punto final:", "Endpunkt:", "Point d'arrivée :"]),
    ("Differenza:", ["Difference:", "Diferencia:", "Differenz:", "Différence :"]),
    ("Angolo:", ["Angle:", "Ángulo:", "Winkel:", "Angle :"]),
    ("Raggio dell'arco:", ["Arc radius:", "Radio del arco:", "Bogenradius:", "Rayon de l'arc :"]),
    ("Centro dell'arco:", ["Arc center:", "Centro del arco:", "Bogenmittelpunkt:", "Centre de l'arc :"]),
    ("Cambia unità (mm / pollici)", ["Switch units (mm / inches)", "Cambiar unidades (mm / pulgadas)", "Einheit wechseln (mm / Zoll)", "Changer d'unité (mm / pouces)"]),
    ("Riempimento", ["Fill", "Relleno", "Füllen", "Remplissage"]),
    ("Riempimento offset", ["Offset Fill", "Relleno offset", "Versatzfüllung", "Remplissage décalé"]),
    ("Nome sottolivello", ["Sub-layer name", "Nombre de subcapa", "Unterebenenname", "Nom du sous-calque"]),
    ("Modalità potenza costante", ["Constant power mode", "Modo de potencia constante", "Konstante Leistung", "Mode puissance constante"]),
    ("Il laser resta a potenza costante (M3) anche nelle curve", ["The laser keeps constant power (M3), also in corners", "El láser mantiene potencia constante (M3), también en curvas", "Der Laser hält konstante Leistung (M3), auch in Kurven", "Le laser garde une puissance constante (M3), même dans les courbes"]),
    ("Riempimento bidirezionale", ["Bi-directional fill", "Relleno bidireccional", "Bidirektionale Füllung", "Remplissage bidirectionnel"]),
    ("Sovrascansione", ["Overscanning", "Sobreescaneo", "Überscannen", "Surbalayage"]),
    ("Intervallo linea (mm)", ["Line interval (mm)", "Intervalo de línea (mm)", "Zeilenabstand (mm)", "Intervalle de ligne (mm)"]),
    ("Linee per pollice", ["Lines per inch", "Líneas por pulgada", "Linien pro Zoll", "Lignes par pouce"]),
    ("Angolo di scansione (gradi)", ["Scan angle (degrees)", "Ángulo de escaneo (grados)", "Scanwinkel (Grad)", "Angle de balayage (degrés)"]),
    ("Numero di passaggi", ["Number of passes", "Número de pasadas", "Anzahl Durchgänge", "Nombre de passes"]),
    ("Offset Z (mm)", ["Z offset (mm)", "Desfase Z (mm)", "Z-Versatz (mm)", "Décalage Z (mm)"]),
    ("Fase Z per passaggio (mm)", ["Z step per pass (mm)", "Paso Z por pasada (mm)", "Z-Schritt pro Durchgang (mm)", "Pas Z par passe (mm)"]),
    ("(nessuno)", ["(none)", "(ninguno)", "(keine)", "(aucun)"]),
    ("Per cambiare il raggruppamento disattiva Riempimento completo nella scheda Avanzate", ["To change fill grouping, disable Flood Fill in the Advanced tab", "Para cambiar la agrupación, desactiva Relleno completo en la pestaña Avanzado", "Um die Gruppierung zu ändern, Flutfüllung im Reiter Erweitert ausschalten", "Pour changer le regroupement, désactivez Remplissage complet dans l'onglet Avancé"]),
    ("Riempi tutte le forme contemporaneamente", ["Fill all shapes at once", "Rellenar todas las formas a la vez", "Alle Formen gleichzeitig füllen", "Remplir toutes les formes à la fois"]),
    ("Riempi i gruppi insieme", ["Fill groups together", "Rellenar los grupos juntos", "Gruppen zusammen füllen", "Remplir les groupes ensemble"]),
    ("Riempi le forme singolarmente", ["Fill shapes individually", "Rellenar las formas una a una", "Formen einzeln füllen", "Remplir les formes individuellement"]),
    ("Lunghezza rampa", ["Ramp length", "Longitud de rampa", "Rampenlänge", "Longueur de rampe"]),
    ("La potenza sale dal minimo al massimo entro questa distanza dal bordo (mm)", ["Power rises from min to max within this distance from the edge (mm)", "La potencia sube de mín. a máx. dentro de esta distancia del borde (mm)", "Die Leistung steigt innerhalb dieses Randabstands von Min. auf Max. (mm)", "La puissance monte du min au max sur cette distance depuis le bord (mm)"]),
    ("Bordo esterno rampa", ["Ramp outer edge", "Rampa en borde exterior", "Rampe am Außenrand", "Rampe sur le bord extérieur"]),
    ("Applica la rampa anche ai bordi esterni, non solo a quelli interni (per i timbri di solito si lascia spenta)", ["Ramps the outer edges too, not only the inner ones (usually left off for stamps)", "Aplica la rampa también a los bordes exteriores, no solo a los interiores (para sellos suele dejarse desactivada)", "Rampe auch an den Außenrändern, nicht nur an den Innenrändern (für Stempel meist ausgeschaltet)", "Applique la rampe aussi aux bords extérieurs, pas seulement aux bords intérieurs (en général désactivée pour les tampons)"]),
    ("Riempimento completo", ["Flood fill", "Relleno completo", "Flutfüllung", "Remplissage complet"]),
    ("Riempie zona per zona, senza attraversare gli spazi vuoti", ["Fills area by area without crossing empty gaps", "Rellena zona por zona sin cruzar huecos", "Füllt Bereich für Bereich, ohne Lücken zu überqueren", "Remplit zone par zone sans traverser les vides"]),
    ("Nessuna opzione avanzata per il riempimento offset.", ["No advanced options for offset fill.", "No hay opciones avanzadas para el relleno offset.", "Keine erweiterten Optionen für die Versatzfüllung.", "Aucune option avancée pour le remplissage décalé."]),
    ("Potenza minima (%)", ["Min power (%)", "Potencia mínima (%)", "Minimale Leistung (%)", "Puissance minimale (%)"]),
    ("Rapporto 1:1", ["1:1 ratio", "Proporción 1:1", "Verhältnis 1:1", "Rapport 1:1"]),
    ("Option: rapporto 1:1 · Cmd: dal centro", ["Option: 1:1 ratio · Cmd: from centre", "Opción: proporción 1:1 · Cmd: desde el centro", "Wahltaste: 1:1 · Cmd: von der Mitte", "Option : rapport 1:1 · Cmd : depuis le centre"]),
    ("Passa sopra una forma o trascina per misurare.", ["Hover a shape, or drag to measure.", "Pasa sobre una forma o arrastra para medir.", "Über eine Form fahren oder ziehen, um zu messen.", "Survolez une forme ou faites glisser pour mesurer."]),
    ("{}x, {}y", ["{}x, {}y", "{}x, {}y", "{}x, {}y", "{}x, {}y"]),
    // status messages
    ("Pronto", ["Ready", "Listo", "Bereit", "Prêt"]),
    ("Annullato", ["Undone", "Deshecho", "Rückgängig gemacht", "Annulé"]),
    ("Ripetuto", ["Redone", "Rehecho", "Wiederholt", "Rétabli"]),
    ("Scollegato", ["Disconnected", "Desconectado", "Getrennt", "Déconnecté"]),
    ("Collegato", ["Connected", "Conectado", "Verbunden", "Connecté"]),
    ("RayEtch 1.0 — software laser libero, licenza open source Apache 2.0. Nessuna attivazione richiesta.", ["RayEtch 1.0 — free laser software, open-source Apache 2.0 licence. No activation required.", "RayEtch 1.0 — software láser libre, licencia de código abierto Apache 2.0. No requiere activación.", "RayEtch 1.0 — freie Lasersoftware, Open-Source-Lizenz Apache 2.0. Keine Aktivierung nötig.", "RayEtch 1.0 — logiciel laser libre, licence open source Apache 2.0. Aucune activation requise."]),
    ("Progetto RayEtch", ["RayEtch project", "Proyecto RayEtch", "RayEtch-Projekt", "Projet RayEtch"]),
    ("Supported files", ["Supported files", "Archivos compatibles", "Unterstützte Dateien", "Fichiers pris en charge"]),
    ("Images", ["Images", "Imágenes", "Bilder", "Images"]),
    ("Tutti supportati", ["All supported", "Todos los compatibles", "Alle unterstützten", "Tous pris en charge"]),
    ("File di immagine", ["Image files", "Archivos de imagen", "Bilddateien", "Fichiers image"]),
    ("File vettoriali", ["Vector files", "Archivos vectoriales", "Vektordateien", "Fichiers vectoriels"]),
    ("File di oggetti 3D", ["3D object files", "Archivos de objetos 3D", "3D-Objektdateien", "Fichiers d'objets 3D"]),
    ("File PCB", ["PCB files", "Archivos PCB", "PCB-Dateien", "Fichiers PCB"]),
    ("Il file non contiene forme utilizzabili.", ["The file contains no usable shapes.", "El archivo no contiene formas utilizables.", "Die Datei enthält keine verwendbaren Formen.", "Le fichier ne contient aucune forme utilisable."]),
    ("Formato di file non supportato: .{}", ["Unsupported file format: .{}", "Formato de archivo no compatible: .{}", "Nicht unterstütztes Dateiformat: .{}", "Format de fichier non pris en charge : .{}"]),
    ("Impossibile leggere il file: {}", ["Could not read the file: {}", "No se pudo leer el archivo: {}", "Datei konnte nicht gelesen werden: {}", "Impossible de lire le fichier : {}"]),
    ("Nuovo progetto creato", ["New project", "Nuevo proyecto", "Neues Projekt", "Nouveau projet"]),
    ("Aperto {}", ["Opened {}", "Abierto {}", "Geöffnet: {}", "Ouvert : {}"]),
    ("Impossibile aprire il progetto: {}", ["Could not open the project: {}", "No se pudo abrir el proyecto: {}", "Projekt konnte nicht geöffnet werden: {}", "Impossible d'ouvrir le projet : {}"]),
    ("File di progetto salvato come {}.", ["Project file saved as {}.", "Archivo de proyecto guardado como {}.", "Projektdatei gespeichert als {}.", "Fichier de projet enregistré sous {}."]),
    ("Salvataggio non riuscito: {}", ["Save failed: {}", "Error al guardar: {}", "Speichern fehlgeschlagen: {}", "Échec de l'enregistrement : {}"]),
    ("Salvato {}", ["Saved {}", "Guardado {}", "Gespeichert: {}", "Enregistré : {}"]),
    ("Impossibile salvare: {}", ["Could not save: {}", "No se pudo guardar: {}", "Speichern fehlgeschlagen: {}", "Impossible d'enregistrer : {}"]),
    ("Importato {}", ["Imported {}", "Importado {}", "Importiert: {}", "Importé : {}"]),
    ("Esportato {}", ["Exported {}", "Exportado {}", "Exportiert: {}", "Exporté : {}"]),
    ("Impossibile esportare: {}", ["Could not export: {}", "No se pudo exportar: {}", "Export fehlgeschlagen: {}", "Impossible d'exporter : {}"]),
    ("Niente da emettere: aggiungi forme su un livello con Emissione attiva.", ["Nothing to output: add shapes on a layer with Output on.", "Nada que enviar: añade formas en una capa con Salida activa.", "Nichts auszugeben: Formen auf einer Ebene mit aktiver Ausgabe hinzufügen.", "Rien à produire : ajoutez des formes sur un calque avec Sortie activée."]),
    ("G-code salvato in {}", ["G-code saved to {}", "G-code guardado en {}", "G-Code gespeichert in {}", "G-code enregistré dans {}"]),
    ("Impossibile salvare il G-code: {}", ["Could not save the G-code: {}", "No se pudo guardar el G-code: {}", "G-Code konnte nicht gespeichert werden: {}", "Impossible d'enregistrer le G-code : {}"]),
    ("Collega prima un laser (scheda Laser) oppure usa Salva G-code.", ["Connect a laser first (Laser tab), or use Save G-code.", "Conecta primero un láser (pestaña Láser) o usa Guardar G-code.", "Zuerst einen Laser verbinden (Reiter Laser) oder G-Code speichern.", "Connectez d'abord un laser (onglet Laser) ou utilisez Enregistrer le G-code."]),
    ("Lavoro avviato", ["Job started", "Trabajo iniciado", "Auftrag gestartet", "Travail démarré"]),
    ("Collega prima un laser.", ["Connect a laser first.", "Conecta primero un láser.", "Zuerst einen Laser verbinden.", "Connectez d'abord un laser."]),
    ("In esecuzione {}", ["Running {}", "Ejecutando {}", "Läuft: {}", "En cours : {}"]),
    ("Niente da inquadrare.", ["Nothing to frame.", "Nada que encuadrar.", "Nichts zum Umfahren.", "Rien à cadrer."]),
    ("Nessun laser collegato.", ["No laser connected.", "Ningún láser conectado.", "Kein Laser verbunden.", "Aucun laser connecté."]),
    ("Collegato a {}", ["Connected to {}", "Conectado a {}", "Verbunden mit {}", "Connecté à {}"]),
    ("Lavoro terminato", ["Job finished", "Trabajo terminado", "Auftrag beendet", "Travail terminé"]),
    ("Duplicato (le copie sono sopra gli originali)", ["Duplicated (copies sit on top of the originals)", "Duplicado (las copias están sobre los originales)", "Dupliziert (Kopien liegen über den Originalen)", "Dupliqué (les copies sont sur les originaux)"]),
    ("Seleziona almeno 2 oggetti da raggruppare.", ["Select at least 2 objects to group.", "Selecciona al menos 2 objetos para agrupar.", "Mindestens 2 Objekte zum Gruppieren auswählen.", "Sélectionnez au moins 2 objets à grouper."]),
    ("Raggruppati {} oggetti", ["Grouped {} objects", "{} objetos agrupados", "{} Objekte gruppiert", "{} objets groupés"]),
    ("Nessun gruppo selezionato.", ["No group selected.", "Ningún grupo seleccionado.", "Keine Gruppe ausgewählt.", "Aucun groupe sélectionné."]),
    ("Gruppo separato", ["Group split", "Grupo separado", "Gruppierung aufgehoben", "Groupe dissocié"]),
    ("Seleziona almeno 2 oggetti: si allineano all'ultimo selezionato.", ["Select at least 2 objects: they align to the last one selected.", "Selecciona al menos 2 objetos: se alinean al último seleccionado.", "Mindestens 2 Objekte wählen: sie richten sich am zuletzt gewählten aus.", "Sélectionnez au moins 2 objets : ils s'alignent sur le dernier sélectionné."]),
    ("Seleziona almeno 3 oggetti da distribuire.", ["Select at least 3 objects to distribute.", "Selecciona al menos 3 objetos para distribuir.", "Mindestens 3 Objekte zum Verteilen auswählen.", "Sélectionnez au moins 3 objets à répartir."]),
    ("Seleziona almeno 2 oggetti.", ["Select at least 2 objects.", "Selecciona al menos 2 objetos.", "Mindestens 2 Objekte auswählen.", "Sélectionnez au moins 2 objets."]),
    ("Le nuove forme vanno sul livello {}", ["New shapes go on layer {}", "Las formas nuevas van a la capa {}", "Neue Formen kommen auf Ebene {}", "Les nouvelles formes vont sur le calque {}"]),
    ("<senza titolo>", ["<untitled>", "<sin título>", "<unbenannt>", "<sans titre>"]),
    ("Sposto il laser a {}, {}", ["Moving the laser to {}, {}", "Moviendo el láser a {}, {}", "Laser fährt zu {}, {}", "Déplacement du laser vers {}, {}"]),
    ("Impossibile aprire {}: {}", ["Could not open {}: {}", "No se pudo abrir {}: {}", "{} konnte nicht geöffnet werden: {}", "Impossible d'ouvrir {} : {}"]),
    ("Collegamento perso: {}", ["Connection lost: {}", "Conexión perdida: {}", "Verbindung verloren: {}", "Connexion perdue : {}"]),
    ("Impossibile leggere l'SVG: {}", ["Could not read the SVG: {}", "No se pudo leer el SVG: {}", "SVG konnte nicht gelesen werden: {}", "Impossible de lire le SVG : {}"]),
    ("Il file SVG non contiene forme utilizzabili.", ["The SVG file has no usable shapes.", "El archivo SVG no contiene formas utilizables.", "Die SVG-Datei enthält keine verwendbaren Formen.", "Le fichier SVG ne contient aucune forme utilisable."]),
    ("Impossibile aprire l'immagine: {}", ["Could not open the picture: {}", "No se pudo abrir la imagen: {}", "Bild konnte nicht geöffnet werden: {}", "Impossible d'ouvrir l'image : {}"]),
    // windows and menus added in later rounds (Strumenti laser, Strumenti Web, Organizza, Segnala un problema…)
    ("(File mancante) ", ["(Missing file) ", "(Archivo faltante) ", "(Datei fehlt) ", "(Fichier manquant)"]),
    ("(nessuno spessore)", ["(no thickness)", "(sin espesor)", "(keine Stärke)", "(aucune épaisseur)"]),
    ("(senza nome)", ["(unnamed)", "(sin nombre)", "(unbenannt)", "(sans nom)"]),
    ("0° e 180°", ["0° and 180°", "0° y 180°", "0° und 180°", "0° et 180°"]),
    ("1. Apri…  2. Clicca…  (facoltativo)", ["1. Open…  2. Click…  (optional)", "1. Abre…  2. Haz clic…  (opcional)", "1. Öffnen…  2. Klicken…  (optional)", "1. Ouvrir…  2. Cliquer…  (facultatif)"]),
    ("1. Stampa il disegno con i due target (per esempio due crocette) e mettilo nel laser.", ["1. Print the design with the two targets (for example two crosses) and put it in the laser.", "1. Imprime el diseño con los dos objetivos (por ejemplo dos cruces) y colócalo en el láser.", "1. Drucke das Design mit den zwei Zielmarken (zum Beispiel zwei Kreuze) und lege es in den Laser.", "1. Imprimez le dessin avec les deux cibles (par exemple deux croix) et placez-le dans le laser."]),
    ("2. Seleziona il primo target nel disegno, sposta il laser sul suo centro stampato e premi «Imposta primo target».", ["2. Select the first target in the design, move the laser to its printed centre and press «Set first target».", "2. Selecciona el primer objetivo en el diseño, mueve el láser a su centro impreso y pulsa «Fijar primer objetivo».", "2. Wähle die erste Zielmarke im Design, fahre den Laser auf ihre gedruckte Mitte und drücke «Erstes Ziel setzen».", "2. Sélectionnez la première cible dans le dessin, amenez le laser sur son centre imprimé et appuyez sur «Définir la première cible»."]),
    ("3. Seleziona il secondo target, sposta il laser sul suo centro e premi «Imposta secondo target».", ["3. Select the second target, move the laser to its centre and press «Set second target».", "3. Selecciona el segundo objetivo, mueve el láser a su centro y pulsa «Fijar segundo objetivo».", "3. Wähle die zweite Zielmarke, fahre den Laser auf ihre Mitte und drücke «Zweites Ziel setzen».", "3. Sélectionnez la deuxième cible, amenez le laser sur son centre et appuyez sur «Définir la deuxième cible»."]),
    ("72 DPI - Illustrator", ["72 DPI - Illustrator", "72 DPI - Illustrator", "72 DPI - Illustrator", "72 DPI - Illustrator"]),
    ("96 DPI - InkScape (predefinito)", ["96 DPI - InkScape (default)", "96 DPI - InkScape (predeterminado)", "96 DPI - InkScape (Standard)", "96 DPI - InkScape (par défaut)"]),
    ("<Nessuna libreria>", ["<No library>", "<Ninguna biblioteca>", "<Keine Bibliothek>", "<Aucune bibliothèque>"]),
    ("A Asse", ["A Axis", "Eje A", "A-Achse", "Axe A"]),
    ("Abilita antialiasing (più lento, ma migliore)", ["Enable antialiasing (slower, but better)", "Activar antialiasing (más lento, pero mejor)", "Kantenglättung aktivieren (langsamer, aber besser)", "Activer l'anticrénelage (plus lent, mais meilleur)"]),
    ("Abilita comandi Laser 2", ["Enable Laser 2 commands", "Activar comandos del Láser 2", "Laser-2-Befehle aktivieren", "Activer les commandes du Laser 2"]),
    ("Abilita il supporto del testo da destra a sinistra", ["Enable right-to-left text support", "Activar el soporte de texto de derecha a izquierda", "Unterstützung für Rechts-nach-links-Text aktivieren", "Activer la prise en charge du texte de droite à gauche"]),
    ("Abilita la lista di controllo lavori", ["Enable job checklist", "Activar la lista de control de trabajos", "Auftrags-Checkliste aktivieren", "Activer la liste de contrôle des travaux"]),
    ("Abilita offset laser 2", ["Enable Laser 2 offset", "Activar desplazamiento del láser 2", "Laser-2-Versatz aktivieren", "Activer le décalage du laser 2"]),
    ("Abilita offset puntatore", ["Enable pointer offset", "Activar desplazamiento del puntero", "Pointer-Versatz aktivieren", "Activer le décalage du pointeur"]),
    ("Abilita porta di accesso API permanente", ["Enable permanent API access port", "Activar puerto de acceso API permanente", "Permanenten API-Zugangsport aktivieren", "Activer le port d'accès API permanent"]),
    ("Abilita regolazione offset di scansione", ["Enable scanning offset adjustment", "Activar ajuste de desplazamiento de escaneo", "Scan-Versatzkorrektur aktivieren", "Activer le réglage du décalage de balayage"]),
    ("Abilita rotazione", ["Enable rotary", "Activar rotativo", "Drehachse aktivieren", "Activer le rotatif"]),
    ("Accelerazione incisione X:", ["Engrave acceleration X:", "Aceleración de grabado X:", "Gravurbeschleunigung X:", "Accélération de gravure X :"]),
    ("Accelerazione taglio X:", ["Cut acceleration X:", "Aceleración de corte X:", "Schneidbeschleunigung X:", "Accélération de coupe X :"]),
    ("Acceso: la posizione del laser è mostrata nelle coordinate della macchina (MPos); spento: in quelle di lavoro (WPos)", ["On: the laser position is shown in machine coordinates (MPos); off: in work coordinates (WPos)", "Activado: la posición del láser se muestra en coordenadas de máquina (MPos); desactivado: en las de trabajo (WPos)", "An: die Laserposition wird in Maschinenkoordinaten (MPos) angezeigt; aus: in Arbeitskoordinaten (WPos)", "Activé : la position du laser est affichée en coordonnées machine (MPos) ; désactivé : en coordonnées de travail (WPos)"]),
    ("Accesso al laser", ["Laser access", "Acceso al láser", "Laserzugriff", "Accès au laser"]),
    ("Accesso al laser concesso: lo cerco di nuovo…", ["Laser access granted: looking for it again…", "Acceso al láser concedido: lo busco de nuevo…", "Laserzugriff erteilt: suche ihn erneut…", "Accès au laser accordé : nouvelle recherche…"]),
    ("Accesso non concesso: {}", ["Access not granted: {}", "Acceso no concedido: {}", "Zugriff nicht erteilt: {}", "Accès non accordé : {}"]),
    ("Aggancia agli oggetti", ["Snap to objects", "Ajustar a objetos", "An Objekten einrasten", "Aimanter aux objets"]),
    ("Aggancia alla griglia", ["Snap to grid", "Ajustar a la cuadrícula", "Am Raster einrasten", "Aimanter à la grille"]),
    ("Aggancio", ["Snapping", "Ajuste", "Einrasten", "Aimantation"]),
    ("Aggiorna", ["Refresh", "Actualizar", "Aktualisieren", "Actualiser"]),
    ("Aggiorna la voce della libreria dal livello attualmente selezionato", ["Update the library entry from the currently selected layer", "Actualizar la entrada de la biblioteca desde la capa seleccionada", "Bibliothekseintrag aus der aktuell gewählten Ebene aktualisieren", "Mettre à jour l'entrée de la bibliothèque depuis le calque sélectionné"]),
    ("Aggiungi", ["Add", "Añadir", "Hinzufügen", "Ajouter"]),
    ("Aggiungi linguette", ["Add tabs", "Añadir pestañas", "Haltestege hinzufügen", "Ajouter des attaches"]),
    ("Alla velocità indicata, le righe incise da destra a sinistra vengono spostate di questa distanza, così combaciano con quelle da sinistra a destra", ["At the given speed, lines engraved right to left are shifted by this distance so they line up with those engraved left to right", "A la velocidad indicada, las líneas grabadas de derecha a izquierda se desplazan esta distancia para coincidir con las de izquierda a derecha", "Bei der angegebenen Geschwindigkeit werden von rechts nach links gravierte Zeilen um diesen Abstand verschoben, damit sie zu den von links nach rechts gravierten passen", "À la vitesse indiquée, les lignes gravées de droite à gauche sont décalées de cette distance pour s'aligner sur celles gravées de gauche à droite"]),
    ("Allinea output ai target", ["Align output to targets", "Alinear la salida a los objetivos", "Ausgabe an Zielen ausrichten", "Aligner la sortie sur les cibles"]),
    ("Altezza predefinita", ["Default height", "Altura predeterminada", "Standardhöhe", "Hauteur par défaut"]),
    ("Altre opzioni", ["More options", "Más opciones", "Weitere Optionen", "Plus d'options"]),
    ("Ancora in alto", ["Dock top", "Anclar arriba", "Oben andocken", "Ancrer en haut"]),
    ("Ancora in basso", ["Dock bottom", "Anclar abajo", "Unten andocken", "Ancrer en bas"]),
    ("Ancoraggio a destra", ["Dock right", "Anclar a la derecha", "Rechts andocken", "Ancrer à droite"]),
    ("Ancoraggio a sinistra", ["Dock left", "Anclar a la izquierda", "Links andocken", "Ancrer à gauche"]),
    ("Angolo finale", ["End angle", "Ángulo final", "Endwinkel", "Angle de fin"]),
    ("Angolo iniziale", ["Start angle", "Ángulo inicial", "Startwinkel", "Angle de départ"]),
    ("Annulla ({} passi)", ["Undo ({} steps)", "Deshacer ({} pasos)", "Rückgängig ({} Schritte)", "Annuler ({} étapes)"]),
    ("Annulla cronologia", ["Undo history", "Historial de deshacer", "Rückgängig-Verlauf", "Historique des annulations"]),
    ("Annulla la creazione/modifica di questa voce", ["Cancel creating/editing this entry", "Cancelar la creación/edición de esta entrada", "Erstellen/Bearbeiten dieses Eintrags abbrechen", "Annuler la création/modification de cette entrée"]),
    ("Anteprima di stampa aperta: stampa dal visualizzatore (scala 100%).", ["Print preview open: print from the viewer (100% scale).", "Vista previa de impresión abierta: imprime desde el visor (escala 100%).", "Druckvorschau geöffnet: aus dem Betrachter drucken (Maßstab 100%).", "Aperçu avant impression ouvert : imprimez depuis la visionneuse (échelle 100 %)."]),
    ("Anteprima impostazioni", ["Preview settings", "Ajustes de vista previa", "Vorschau-Einstellungen", "Réglages de l'aperçu"]),
    ("Anteprima qualità:", ["Preview quality:", "Calidad de vista previa:", "Vorschauqualität:", "Qualité de l'aperçu :"]),
    ("Applica tracciato al testo", ["Apply path to text", "Aplicar trazado al texto", "Pfad auf Text anwenden", "Appliquer un tracé au texte"]),
    ("Apri", ["Open", "Abrir", "Öffnen", "Ouvrir"]),
    ("Apri GitHub con il testo già scritto", ["Open GitHub with the text already written", "Abrir GitHub con el texto ya escrito", "GitHub mit dem bereits geschriebenen Text öffnen", "Ouvrir GitHub avec le texte déjà rédigé"]),
    ("Apri cartella Preferiti", ["Open preferences folder", "Abrir carpeta de preferencias", "Einstellungsordner öffnen", "Ouvrir le dossier des préférences"]),
    ("Archivio non leggibile: {}", ["Archive not readable: {}", "Archivo no legible: {}", "Archiv nicht lesbar: {}", "Archive illisible : {}"]),
    ("Area di lavoro", ["Work area", "Área de trabajo", "Arbeitsbereich", "Zone de travail"]),
    ("Aria compressa", ["Air assist", "Asistencia de aire", "Luftunterstützung", "Assistance d'air"]),
    ("Asse rotazione", ["Rotary axis", "Eje rotativo", "Drehachse", "Axe rotatif"]),
    ("Assegna", ["Assign", "Asignar", "Zuweisen", "Attribuer"]),
    ("Assistente booleano", ["Boolean assistant", "Asistente booleano", "Boolescher Assistent", "Assistant booléen"]),
    ("Attuale", ["Current", "Actual", "Aktuell", "Actuel"]),
    ("Autenticazione", ["Authentication", "Autenticación", "Authentifizierung", "Authentification"]),
    ("Avanzamento automatico", ["Auto advance", "Avance automático", "Automatisch weiterzählen", "Avance automatique"]),
    ("Avvia la procedura guidata", ["Start the wizard", "Iniciar el asistente", "Assistent starten", "Lancer l'assistant"]),
    ("Avvia sempre dalla home", ["Always start from home", "Iniciar siempre desde el inicio", "Immer auf der Startseite beginnen", "Toujours démarrer depuis l'accueil"]),
    ("Avvio ignorato: la finestra di RayEtch non è attiva", ["Start ignored: the RayEtch window is not active", "Inicio ignorado: la ventana de RayEtch no está activa", "Start ignoriert: das RayEtch-Fenster ist nicht aktiv", "Démarrage ignoré : la fenêtre de RayEtch n'est pas active"]),
    ("Avviso sul servizio di terze parti", ["Third-party service notice", "Aviso de servicio de terceros", "Hinweis zu Drittanbieterdiensten", "Avis sur les services tiers"]),
    ("Bitmap elaborata salvata in {}", ["Processed bitmap saved to {}", "Mapa de bits procesado guardado en {}", "Bearbeitete Bitmap gespeichert in {}", "Bitmap traité enregistré dans {}"]),
    ("Blocca le forme selezionate", ["Lock selected shapes", "Bloquear las formas seleccionadas", "Gewählte Formen sperren", "Verrouiller les formes sélectionnées"]),
    ("Bordi", ["Edges", "Bordes", "Kanten", "Bords"]),
    ("Breve descrizione del taglio (leggera incisione, taglio, ecc..)", ["Short description of the cut (light engrave, cut, etc.)", "Breve descripción del corte (grabado ligero, corte, etc.)", "Kurze Beschreibung des Schnitts (leichte Gravur, Schnitt usw.)", "Courte description de la coupe (gravure légère, coupe, etc.)"]),
    ("Capovolgi orizzontalmente", ["Flip horizontally", "Voltear horizontalmente", "Horizontal spiegeln", "Retourner horizontalement"]),
    ("Capovolgi verticalmente", ["Flip vertically", "Voltear verticalmente", "Vertikal spiegeln", "Retourner verticalement"]),
    ("Carattere predefinito", ["Default font", "Fuente predeterminada", "Standardschrift", "Police par défaut"]),
    ("Carica le impostazioni di livello predefinite su nuovo o riavvia", ["Load default layer settings on new or restart", "Cargar los ajustes de capa predeterminados al crear nuevo o reiniciar", "Standard-Ebeneneinstellungen bei Neu oder Neustart laden", "Charger les réglages de calque par défaut au nouveau projet ou au redémarrage"]),
    ("Carica libreria", ["Load library", "Cargar biblioteca", "Bibliothek laden", "Charger la bibliothèque"]),
    ("Carica preferenze di backup", ["Load backup preferences", "Cargar preferencias de respaldo", "Sicherungseinstellungen laden", "Charger les préférences de sauvegarde"]),
    ("Categoria:", ["Category:", "Categoría:", "Kategorie:", "Catégorie :"]),
    ("Centra le forme importate nella finestra Modifica", ["Center imported shapes in the edit window", "Centrar las formas importadas en la ventana de edición", "Importierte Formen im Bearbeitungsfenster zentrieren", "Centrer les formes importées dans la fenêtre d'édition"]),
    ("Centri", ["Centers", "Centros", "Mittelpunkte", "Centres"]),
    ("Centro X", ["Center X", "Centro X", "Mitte X", "Centre X"]),
    ("Centro Y", ["Center Y", "Centro Y", "Mitte Y", "Centre Y"]),
    ("Cerchi selezionati: {}", ["Circles selected: {}", "Círculos seleccionados: {}", "Kreise ausgewählt: {}", "Cercles sélectionnés : {}"]),
    ("Cerchio tangente: fai clic dove mettere il cerchio", ["Tangent circle: click where to put the circle", "Círculo tangente: haz clic donde colocar el círculo", "Tangentialkreis: klicke, wo der Kreis liegen soll", "Cercle tangent : cliquez où placer le cercle"]),
    ("Cerchio tangente: fai clic sulla prima linea", ["Tangent circle: click the first line", "Círculo tangente: haz clic en la primera línea", "Tangentialkreis: klicke auf die erste Linie", "Cercle tangent : cliquez sur la première ligne"]),
    ("Cerchio tangente: fai clic sulla seconda linea", ["Tangent circle: click the second line", "Círculo tangente: haz clic en la segunda línea", "Tangentialkreis: klicke auf die zweite Linie", "Cercle tangent : cliquez sur la deuxième ligne"]),
    ("Chiedi di segnalare i crash", ["Ask to report crashes", "Pedir informar de los fallos", "Fragen, ob Abstürze gemeldet werden", "Demander de signaler les plantages"]),
    ("Chilometri", ["Kilometres", "Kilómetros", "Kilometer", "Kilomètres"]),
    ("Chiude i tracciati aperti le cui estremità distano meno della tolleranza, unendo i pezzi che si toccano.", ["Closes open paths whose ends are closer than the tolerance, joining pieces that touch.", "Cierra los trazados abiertos cuyos extremos distan menos que la tolerancia, uniendo las piezas que se tocan.", "Schließt offene Pfade, deren Enden näher als die Toleranz liegen, und verbindet sich berührende Teile.", "Ferme les tracés ouverts dont les extrémités sont plus proches que la tolérance, en joignant les morceaux qui se touchent."]),
    ("Chiudi automaticamente tolleranza (mm)", ["Auto-close tolerance (mm)", "Tolerancia de cierre automático (mm)", "Toleranz für automatisches Schließen (mm)", "Tolérance de fermeture automatique (mm)"]),
    ("Chiudi i percorsi selezionati con tolleranza", ["Close selected paths with tolerance", "Cerrar los trazados seleccionados con tolerancia", "Gewählte Pfade mit Toleranz schließen", "Fermer les tracés sélectionnés avec tolérance"]),
    ("Chiudi tracciato", ["Close path", "Cerrar trazado", "Pfad schließen", "Fermer le tracé"]),
    ("Chiusura", ["Closing", "Cierre", "Schließen", "Fermeture"]),
    ("Circonferenza", ["Circumference", "Circunferencia", "Umfang", "Circonférence"]),
    ("Cognome", ["Last name", "Apellido", "Nachname", "Nom"]),
    ("Collega il livello selezionato a questa voce: le modifiche alla libreria si riflettono sul livello", ["Link the selected layer to this entry: library changes show on the layer", "Vincular la capa seleccionada a esta entrada: los cambios en la biblioteca se reflejan en la capa", "Gewählte Ebene mit diesem Eintrag verknüpfen: Bibliotheksänderungen wirken sich auf die Ebene aus", "Lier le calque sélectionné à cette entrée : les changements de la bibliothèque s'appliquent au calque"]),
    ("Collega le unità di controllo e di progettazione", ["Link control and design units", "Vincular unidades de control y de diseño", "Steuer- und Designeinheiten verknüpfen", "Lier les unités de contrôle et de conception"]),
    ("Collegato a: {} > {} > {}", ["Linked to: {} > {} > {}", "Vinculado a: {} > {} > {}", "Verknüpft mit: {} > {} > {}", "Lié à : {} > {} > {}"]),
    ("Colonne", ["Columns", "Columnas", "Spalten", "Colonnes"]),
    ("Completa la creazione/modifica di questa voce", ["Finish creating/editing this entry", "Completar la creación/edición de esta entrada", "Erstellen/Bearbeiten dieses Eintrags abschließen", "Terminer la création/modification de cette entrée"]),
    ("Comunicazione non riuscita: impossibile leggere la posizione attuale del laser", ["Communication failed: unable to read the current laser position", "Comunicación fallida: no se puede leer la posición actual del láser", "Kommunikation fehlgeschlagen: aktuelle Laserposition kann nicht gelesen werden", "Échec de la communication : impossible de lire la position actuelle du laser"]),
    ("Consenti solo un laser alla volta", ["Allow only one laser at a time", "Permitir solo un láser a la vez", "Nur einen Laser gleichzeitig erlauben", "N'autoriser qu'un laser à la fois"]),
    ("Consenti tutti i domini", ["Allow all domains", "Permitir todos los dominios", "Alle Domains erlauben", "Autoriser tous les domaines"]),
    ("Consigliato", ["Recommended", "Recomendado", "Empfohlen", "Recommandé"]),
    ("Contatto", ["Contact", "Contacto", "Kontakt", "Contact"]),
    ("Contenuto grezzo", ["Raw content", "Contenido sin procesar", "Rohinhalt", "Contenu brut"]),
    ("Contenuto non valido per questo tipo di codice", ["Content not valid for this code type", "Contenido no válido para este tipo de código", "Inhalt für diesen Codetyp ungültig", "Contenu non valide pour ce type de code"]),
    ("Continua", ["Continue", "Continuar", "Weiter", "Continuer"]),
    ("Contrasto", ["Contrast", "Contraste", "Kontrast", "Contraste"]),
    ("Contrasto alto", ["High contrast", "Contraste alto", "Hoher Kontrast", "Contraste élevé"]),
    ("Contrasto basso", ["Low contrast", "Contraste bajo", "Niedriger Kontrast", "Contraste faible"]),
    ("Contrasto griglia", ["Grid contrast", "Contraste de la cuadrícula", "Rasterkontrast", "Contraste de la grille"]),
    ("Contrasto medio", ["Medium contrast", "Contraste medio", "Mittlerer Kontrast", "Contraste moyen"]),
    ("Controlla automaticamente gli aggiornamenti", ["Automatically check for updates", "Buscar actualizaciones automáticamente", "Automatisch nach Updates suchen", "Rechercher automatiquement les mises à jour"]),
    ("Controller GRBL", ["GRBL controller", "Controlador GRBL", "GRBL-Controller", "Contrôleur GRBL"]),
    ("Converte i caratteri di controllo (<RS>, <GS>, ecc.) nei valori ASCII. Non si applica con la modalità di input GS1.", ["Converts control characters (<RS>, <GS>, etc.) to their ASCII values. Not applied in GS1 input mode.", "Convierte los caracteres de control (<RS>, <GS>, etc.) en sus valores ASCII. No se aplica en el modo de entrada GS1.", "Wandelt Steuerzeichen (<RS>, <GS> usw.) in ASCII-Werte um. Gilt nicht im GS1-Eingabemodus.", "Convertit les caractères de contrôle (<RS>, <GS>, etc.) en valeurs ASCII. Ne s'applique pas en mode d'entrée GS1."]),
    ("Converti archi in linee", ["Convert arcs to lines", "Convertir arcos en líneas", "Bögen in Linien umwandeln", "Convertir les arcs en lignes"]),
    ("Converti in bitmap", ["Convert to bitmap", "Convertir en mapa de bits", "In Bitmap umwandeln", "Convertir en bitmap"]),
    ("Converti in percorso", ["Convert to path", "Convertir en trazado", "In Pfad umwandeln", "Convertir en tracé"]),
    ("Convertito in bitmap", ["Converted to bitmap", "Convertido en mapa de bits", "In Bitmap umgewandelt", "Converti en bitmap"]),
    ("Convertito in percorso", ["Converted to path", "Convertido en trazado", "In Pfad umgewandelt", "Converti en tracé"]),
    ("Coordinate della macchina", ["Machine coordinates", "Coordenadas de máquina", "Maschinenkoordinaten", "Coordonnées machine"]),
    ("Copia indirizzo", ["Copy address", "Copiar dirección", "Adresse kopieren", "Copier l'adresse"]),
    ("Copia lungo il percorso", ["Copy along path", "Copiar a lo largo del trazado", "Entlang Pfad kopieren", "Copier le long du tracé"]),
    ("Copia queste impostazioni di taglio della libreria sul livello attualmente selezionato", ["Copy these library cut settings to the currently selected layer", "Copiar estos ajustes de corte de la biblioteca a la capa seleccionada", "Diese Schnitteinstellungen der Bibliothek auf die gewählte Ebene kopieren", "Copier ces réglages de coupe de la bibliothèque sur le calque sélectionné"]),
    ("Copie lungo il percorso: {}", ["Copies along path: {}", "Copias a lo largo del trazado: {}", "Kopien entlang Pfad: {}", "Copies le long du tracé : {}"]),
    ("Cosa ti aspettavi e cosa è successo invece", ["What you expected and what happened instead", "Lo que esperabas y lo que ocurrió en su lugar", "Was du erwartet hast und was stattdessen passiert ist", "Ce que vous attendiez et ce qui s'est passé à la place"]),
    ("Crea codice a barre", ["Create barcode", "Crear código de barras", "Barcode erstellen", "Créer un code-barres"]),
    ("Crea codice a barre: fai clic e trascina per crearlo e dimensionarlo", ["Create barcode: click and drag to create and size it", "Crear código de barras: haz clic y arrastra para crearlo y dimensionarlo", "Barcode erstellen: klicken und ziehen, um ihn zu erstellen und zu skalieren", "Créer un code-barres : cliquez et faites glisser pour le créer et le dimensionner"]),
    ("Crea nuova libreria", ["Create new library", "Crear nueva biblioteca", "Neue Bibliothek erstellen", "Créer une nouvelle bibliothèque"]),
    ("Crea nuovo da livello", ["Create new from layer", "Crear nuevo desde capa", "Neu aus Ebene erstellen", "Créer depuis le calque"]),
    ("Crea un contorno elastico dalla selezione", ["Create rubber band outline from selection", "Crear un contorno elástico de la selección", "Gummiband-Umriss aus Auswahl erstellen", "Créer un contour élastique à partir de la sélection"]),
    ("Crea una copia di questa voce", ["Make a copy of this entry", "Crear una copia de esta entrada", "Kopie dieses Eintrags erstellen", "Créer une copie de cette entrée"]),
    ("Crea una voce della libreria dalle impostazioni del livello selezionato", ["Create a library entry from the selected layer's settings", "Crear una entrada de biblioteca con los ajustes de la capa seleccionada", "Bibliothekseintrag aus den Einstellungen der gewählten Ebene erstellen", "Créer une entrée de bibliothèque à partir des réglages du calque sélectionné"]),
    ("Creata la libreria «La mia libreria»", ["Created the library «My library»", "Creada la biblioteca «Mi biblioteca»", "Bibliothek «Meine Bibliothek» erstellt", "Bibliothèque «Ma bibliothèque» créée"]),
    ("Cursori/Nodi", ["Handles/Nodes", "Manejadores/Nodos", "Griffe/Knoten", "Poignées/Nœuds"]),
    ("Descrivi cosa non funziona: la segnalazione arriva agli sviluppatori su GitHub, non serve un account.", ["Describe what isn't working: the report reaches the developers on GitHub, no account needed.", "Describe lo que no funciona: el informe llega a los desarrolladores en GitHub, no hace falta una cuenta.", "Beschreibe, was nicht funktioniert: die Meldung geht an die Entwickler auf GitHub, kein Konto nötig.", "Décrivez ce qui ne fonctionne pas : le signalement arrive aux développeurs sur GitHub, aucun compte n'est nécessaire."]),
    ("Descrivi cosa non funziona: la segnalazione arriva agli sviluppatori su GitHub.", ["Describe what isn't working: the report reaches the developers on GitHub.", "Describe lo que no funciona: el informe llega a los desarrolladores en GitHub.", "Beschreibe, was nicht funktioniert: die Meldung geht an die Entwickler auf GitHub.", "Décrivez ce qui ne fonctionne pas : le signalement arrive aux développeurs sur GitHub."]),
    ("Descrizione", ["Description", "Descripción", "Beschreibung", "Description"]),
    ("Deve essere selezionata una sola forma. Raggruppa più forme per usarle come target", ["Only one shape must be selected. Group several shapes to use them as a target", "Solo debe estar seleccionada una forma. Agrupa varias formas para usarlas como objetivo", "Es darf nur eine Form ausgewählt sein. Gruppiere mehrere Formen, um sie als Ziel zu verwenden", "Une seule forme doit être sélectionnée. Groupez plusieurs formes pour les utiliser comme cible"]),
    ("Devi spostare il laser sulla posizione del secondo target", ["You must move the laser to the second target's position", "Debes mover el láser a la posición del segundo objetivo", "Du musst den Laser auf die Position des zweiten Ziels fahren", "Vous devez déplacer le laser sur la position de la deuxième cible"]),
    ("Diametro a destra", ["Right diameter", "Diámetro a la derecha", "Durchmesser rechts", "Diamètre à droite"]),
    ("Diametro a sinistra", ["Left diameter", "Diámetro a la izquierda", "Durchmesser links", "Diamètre à gauche"]),
    ("Diametro massimo", ["Maximum diameter", "Diámetro máximo", "Maximaler Durchmesser", "Diamètre maximal"]),
    ("Diametro minimo", ["Minimum diameter", "Diámetro mínimo", "Minimaler Durchmesser", "Diamètre minimal"]),
    ("Diametro oggetto", ["Object diameter", "Diámetro del objeto", "Objektdurchmesser", "Diamètre de l'objet"]),
    ("Digita un nome per inserire questo strumento in un sottomenu", ["Type a name to put this tool in a submenu", "Escribe un nombre para poner esta herramienta en un submenú", "Gib einen Namen ein, um dieses Werkzeug in ein Untermenü zu legen", "Saisissez un nom pour placer cet outil dans un sous-menu"]),
    ("Dimensione", ["Size", "Tamaño", "Größe", "Taille"]),
    ("Dimensione del font", ["Font size", "Tamaño de fuente", "Schriftgröße", "Taille de police"]),
    ("Dimensione icone nella barra degli strumenti", ["Toolbar icon size", "Tamaño de iconos de la barra de herramientas", "Symbolgröße der Werkzeugleiste", "Taille des icônes de la barre d'outils"]),
    ("Dimensione massima sovrapposizione:", ["Maximum overlay size:", "Tamaño máximo de superposición:", "Maximale Überlagerungsgröße:", "Taille maximale de superposition :"]),
    ("Direzione invertita", ["Direction reversed", "Dirección invertida", "Richtung umgekehrt", "Direction inversée"]),
    ("Disegna forma", ["Draw shape", "Dibujar forma", "Form zeichnen", "Dessiner une forme"]),
    ("Distanza del puntatore rosso dal raggio: Inquadra senza laser fa seguire il contorno al puntatore", ["Distance of the red pointer from the beam: Frame without laser makes the pointer follow the outline", "Distancia del puntero rojo al haz: Enmarcar sin láser hace que el puntero siga el contorno", "Abstand des roten Pointers vom Strahl: Rahmen ohne Laser lässt den Pointer dem Umriss folgen", "Distance du pointeur rouge par rapport au faisceau : Cadrer sans laser fait suivre le contour au pointeur"]),
    ("Distanza griglia magnetica", ["Snap grid distance", "Distancia de ajuste a la cuadrícula", "Rasterfangabstand", "Distance d'aimantation de la grille"]),
    ("Distanza snap ad oggetto (Pixel)", ["Object snap distance (pixels)", "Distancia de ajuste a objetos (píxeles)", "Objektfangabstand (Pixel)", "Distance d'aimantation aux objets (pixels)"]),
    ("Distorsione conica", ["Taper warp", "Distorsión cónica", "Konische Verzerrung", "Déformation conique"]),
    ("Dock", ["Dock", "Anclar", "Andocken", "Ancrer"]),
    ("Domini consentiti:", ["Allowed domains:", "Dominios permitidos:", "Erlaubte Domains:", "Domaines autorisés :"]),
    ("Dopo ogni lavoro inviato al laser, Attuale avanza di Incremento; oltre Fine torna a Inizio.", ["After each job sent to the laser, Current advances by Increment; past End it goes back to Start.", "Tras cada trabajo enviado al láser, Actual avanza según Incremento; pasado Fin vuelve a Inicio.", "Nach jedem an den Laser gesendeten Auftrag erhöht sich Aktuell um Schrittweite; nach Ende geht es zurück auf Start.", "Après chaque travail envoyé au laser, Actuel avance de Incrément ; au-delà de Fin, il revient à Début."]),
    ("Download in corso:", ["Downloading:", "Descargando:", "Wird heruntergeladen:", "Téléchargement :"]),
    ("Due punti: fai clic dove portarlo (ruota e scala) · Esc annulla", ["Two points: click where to bring it (rotate and scale) · Esc cancels", "Dos puntos: haz clic donde llevarlo (girar y escalar) · Esc cancela", "Zwei Punkte: klicke, wohin es soll (drehen und skalieren) · Esc bricht ab", "Deux points : cliquez où l'amener (rotation et échelle) · Échap annule"]),
    ("Due punti: fai clic su un punto della selezione", ["Two points: click a point of the selection", "Dos puntos: haz clic en un punto de la selección", "Zwei Punkte: klicke auf einen Punkt der Auswahl", "Deux points : cliquez sur un point de la sélection"]),
    ("Due punti: fai clic sul punto fisso (perno)", ["Two points: click the fixed point (pivot)", "Dos puntos: haz clic en el punto fijo (pivote)", "Zwei Punkte: klicke auf den festen Punkt (Drehpunkt)", "Deux points : cliquez sur le point fixe (pivot)"]),
    ("Duplicati trovati", ["Duplicates found", "Duplicados encontrados", "Duplikate gefunden", "Doublons trouvés"]),
    ("Elabora caratteri di controllo", ["Process control characters", "Procesar caracteres de control", "Steuerzeichen verarbeiten", "Traiter les caractères de contrôle"]),
    ("Elimina duplicati", ["Delete duplicates", "Eliminar duplicados", "Duplikate löschen", "Supprimer les doublons"]),
    ("Elimina forme duplicate", ["Delete duplicate shapes", "Eliminar formas duplicadas", "Doppelte Formen löschen", "Supprimer les formes en double"]),
    ("Elimina la voce della libreria", ["Delete the library entry", "Eliminar la entrada de la biblioteca", "Bibliothekseintrag löschen", "Supprimer l'entrée de la bibliothèque"]),
    ("Email", ["Email", "Correo electrónico", "E-Mail", "E-mail"]),
    ("Esporta archi", ["Export arcs", "Exportar arcos", "Bögen exportieren", "Exporter les arcs"]),
    ("Esporta pacchetto", ["Export bundle", "Exportar paquete", "Paket exportieren", "Exporter le paquet"]),
    ("Esporta preferenze", ["Export preferences", "Exportar preferencias", "Einstellungen exportieren", "Exporter les préférences"]),
    ("Esportazione non riuscita: {}", ["Export failed: {}", "Exportación fallida: {}", "Export fehlgeschlagen: {}", "Échec de l'export : {}"]),
    ("Facoltativa, per essere ricontattato: sarà visibile pubblicamente", ["Optional, to be contacted back: it will be publicly visible", "Opcional, para que te contacten: será visible públicamente", "Optional, um kontaktiert zu werden: wird öffentlich sichtbar sein", "Facultatif, pour être recontacté : sera visible publiquement"]),
    ("Fai clic e trascina per creare e dimensionare un nuovo codice a barre", ["Click and drag to create and size a new barcode", "Haz clic y arrastra para crear y dimensionar un nuevo código de barras", "Klicken und ziehen, um einen neuen Barcode zu erstellen und zu skalieren", "Cliquez et faites glisser pour créer et dimensionner un nouveau code-barres"]),
    ("Alternativa", ["Fallback", "Alternativa", "Ersatz", "Repli"]),
    ("Fare doppio clic sulla selezione per visualizzare la finestra di dialogo Modifica testo", ["Double-click the selection to show the Edit text dialog", "Doble clic en la selección para mostrar el diálogo Editar texto", "Doppelklick auf die Auswahl öffnet den Dialog Text bearbeiten", "Double-cliquer sur la sélection pour afficher la fenêtre Modifier le texte"]),
    ("Fessure ridimensionate: {}", ["Slots resized: {}", "Ranuras redimensionadas: {}", "Schlitze angepasst: {}", "Fentes redimensionnées : {}"]),
    ("File di preferenze non valido: {}", ["Invalid preferences file: {}", "Archivo de preferencias no válido: {}", "Ungültige Einstellungsdatei: {}", "Fichier de préférences non valide : {}"]),
    ("Fine", ["End", "Fin", "Ende", "Fin"]),
    ("Forme aperte su livelli di riempimento: {}", ["Open shapes on fill layers: {}", "Formas abiertas en capas de relleno: {}", "Offene Formen auf Füllebenen: {}", "Formes ouvertes sur des calques de remplissage : {}"]),
    ("Forme aperte: {}", ["Open shapes: {}", "Formas abiertas: {}", "Offene Formen: {}", "Formes ouvertes : {}"]),
    ("Forme bloccate", ["Shapes locked", "Formas bloqueadas", "Formen gesperrt", "Formes verrouillées"]),
    ("Forme contenute: {}", ["Contained shapes: {}", "Formas contenidas: {}", "Enthaltene Formen: {}", "Formes contenues : {}"]),
    ("Forme di taglio", ["Cut shapes", "Formas de corte", "Formen schneiden", "Formes de découpe"]),
    ("Forme duplicate eliminate: {}", ["Duplicate shapes deleted: {}", "Formas duplicadas eliminadas: {}", "Doppelte Formen gelöscht: {}", "Formes en double supprimées : {}"]),
    ("Forme offset", ["Offset shapes", "Desplazar formas", "Formen versetzen", "Décaler les formes"]),
    ("Forme ottimizzate: nodi da {} a {}", ["Shapes optimized: nodes from {} to {}", "Formas optimizadas: nodos de {} a {}", "Formen optimiert: Knoten von {} auf {}", "Formes optimisées : nœuds de {} à {}"]),
    ("Forme più piccole: {}", ["Smaller shapes: {}", "Formas más pequeñas: {}", "Kleinere Formen: {}", "Formes plus petites : {}"]),
    ("Forme saldate", ["Shapes welded", "Formas soldadas", "Formen verschweißt", "Formes soudées"]),
    ("Forme sbloccate", ["Shapes unlocked", "Formas desbloqueadas", "Formen entsperrt", "Formes déverrouillées"]),
    ("Forme tagliate: {} parti", ["Shapes cut: {} parts", "Formas cortadas: {} partes", "Formen geschnitten: {} Teile", "Formes découpées : {} parties"]),
    ("Freccia:", ["Arrow:", "Flecha:", "Pfeil:", "Flèche :"]),
    ("Funzione Booleana Sottrazione", ["Boolean subtraction", "Resta booleana", "Boolesche Subtraktion", "Soustraction booléenne"]),
    ("Fuoco acceso", ["Fire on", "Disparo activado", "Feuer an", "Tir activé"]),
    ("Fuoco spento", ["Fire off", "Disparo desactivado", "Feuer aus", "Tir désactivé"]),
    ("Gamma", ["Gamma", "Gamma", "Gamma", "Gamma"]),
    ("Genera cerchio tangente", ["Generate tangent circle", "Generar círculo tangente", "Tangentialkreis erzeugen", "Générer un cercle tangent"]),
    ("Genera percorso da taglio", ["Generate cut path", "Generar trazado de corte", "Schnittpfad erzeugen", "Générer un tracé de coupe"]),
    ("Gestisci autorizzazioni API", ["Manage API permissions", "Gestionar permisos API", "API-Berechtigungen verwalten", "Gérer les autorisations API"]),
    ("Gestisci dispositivi", ["Manage devices", "Gestionar dispositivos", "Geräte verwalten", "Gérer les appareils"]),
    ("Gestisci libreria", ["Manage library", "Gestionar biblioteca", "Bibliothek verwalten", "Gérer la bibliothèque"]),
    ("Gestisci strumenti utente", ["Manage user tools", "Gestionar herramientas de usuario", "Benutzerwerkzeuge verwalten", "Gérer les outils utilisateur"]),
    ("Gestisci strumenti utente…", ["Manage user tools…", "Gestionar herramientas de usuario…", "Benutzerwerkzeuge verwalten…", "Gérer les outils utilisateur…"]),
    ("Gestisci telecamere", ["Manage cameras", "Gestionar cámaras", "Kameras verwalten", "Gérer les caméras"]),
    ("Grazie! La segnalazione è stata inviata (n. {}).", ["Thank you! The report has been sent (no. {}).", "¡Gracias! El informe se ha enviado (n.º {}).", "Danke! Die Meldung wurde gesendet (Nr. {}).", "Merci ! Le signalement a été envoyé (n° {})."]),
    ("Griglia / Matrice", ["Grid / Array", "Cuadrícula / Matriz", "Raster / Anordnung", "Grille / Matrice"]),
    ("Griglie", ["Grids", "Cuadrículas", "Raster", "Grilles"]),
    ("Gruppi creati: {}", ["Groups created: {}", "Grupos creados: {}", "Gruppen erstellt: {}", "Groupes créés : {}"]),
    ("I domini consentiti si aprono nella finestra dello strumento; gli altri nel browser del computer.", ["Allowed domains open in the tool window; others in the computer's browser.", "Los dominios permitidos se abren en la ventana de la herramienta; los demás en el navegador del equipo.", "Erlaubte Domains öffnen im Werkzeugfenster, andere im Browser des Computers.", "Les domaines autorisés s'ouvrent dans la fenêtre de l'outil ; les autres dans le navigateur de l'ordinateur."]),
    ("I file elencati nel .gbrjob non sono nella stessa cartella: {}", ["The files listed in the .gbrjob are not in the same folder: {}", "Los archivos listados en el .gbrjob no están en la misma carpeta: {}", "Die in der .gbrjob aufgeführten Dateien liegen nicht im selben Ordner: {}", "Les fichiers listés dans le .gbrjob ne sont pas dans le même dossier : {}"]),
    ("I pixel più scuri della soglia diventano forme vettoriali sul livello attuale.", ["Pixels darker than the threshold become vector shapes on the current layer.", "Los píxeles más oscuros que el umbral se convierten en formas vectoriales en la capa actual.", "Pixel, die dunkler als der Schwellenwert sind, werden zu Vektorformen auf der aktuellen Ebene.", "Les pixels plus sombres que le seuil deviennent des formes vectorielles sur le calque actuel."]),
    ("ID del tag non valido (0–{})", ["Invalid tag ID (0–{})", "ID de etiqueta no válido (0–{})", "Ungültige Tag-ID (0–{})", "ID de marqueur non valide (0–{})"]),
    ("Icona:", ["Icon:", "Icono:", "Symbol:", "Icône :"]),
    ("Ignora il pulsante \"Avvio\" se il monitor è spento / inattivo", ["Ignore the \"Start\" button if the monitor is off / idle", "Ignorar el botón \"Iniciar\" si el monitor está apagado / inactivo", "\"Start\"-Taste ignorieren, wenn der Monitor aus / inaktiv ist", "Ignorer le bouton \"Démarrer\" si l'écran est éteint / inactif"]),
    ("Ignora le finestre di dialogo Carica / Salva del sistema", ["Ignore the system Load / Save dialogs", "Ignorar los diálogos Cargar / Guardar del sistema", "System-Dialoge Laden / Speichern ignorieren", "Ignorer les fenêtres Charger / Enregistrer du système"]),
    ("Ignora le forme fuori limite se possibile", ["Ignore out-of-bounds shapes if possible", "Ignorar las formas fuera de límites si es posible", "Formen außerhalb der Grenzen wenn möglich ignorieren", "Ignorer les formes hors limites si possible"]),
    ("Ignora meno di (pixel)", ["Ignore less than (pixels)", "Ignorar menos de (píxeles)", "Weniger als ignorieren (Pixel)", "Ignorer moins de (pixels)"]),
    ("Ignora oggetti di testo", ["Ignore text objects", "Ignorar objetos de texto", "Textobjekte ignorieren", "Ignorer les objets texte"]),
    ("Il G-code non contiene tagli con il laser acceso.", ["The G-code has no cuts with the laser on.", "El G-code no contiene cortes con el láser encendido.", "Der G-Code enthält keine Schnitte mit eingeschaltetem Laser.", "Le G-code ne contient aucune coupe avec le laser allumé."]),
    ("Il PDF non contiene pagine leggibili.", ["The PDF has no readable pages.", "El PDF no contiene páginas legibles.", "Das PDF enthält keine lesbaren Seiten.", "Le PDF ne contient aucune page lisible."]),
    ("Il file .gbrjob non elenca file della scheda.", ["The .gbrjob file lists no board files.", "El archivo .gbrjob no enumera archivos de la placa.", "Die .gbrjob-Datei listet keine Platinendateien auf.", "Le fichier .gbrjob ne liste aucun fichier de carte."]),
    ("Il file .gbrjob non è leggibile: {}", ["The .gbrjob file is not readable: {}", "El archivo .gbrjob no es legible: {}", "Die .gbrjob-Datei ist nicht lesbar: {}", "Le fichier .gbrjob est illisible : {}"]),
    ("Il file DXF non contiene forme utilizzabili.", ["The DXF file has no usable shapes.", "El archivo DXF no contiene formas utilizables.", "Die DXF-Datei enthält keine verwendbaren Formen.", "Le fichier DXF ne contient aucune forme utilisable."]),
    ("Il file DXF non è valido (forse è un DXF binario o non è un DXF).", ["The DXF file is not valid (maybe a binary DXF or not a DXF).", "El archivo DXF no es válido (quizá es un DXF binario o no es un DXF).", "Die DXF-Datei ist ungültig (vielleicht binäres DXF oder kein DXF).", "Le fichier DXF n'est pas valide (peut-être un DXF binaire ou pas un DXF)."]),
    ("Il file Gerber non contiene forme.", ["The Gerber file has no shapes.", "El archivo Gerber no contiene formas.", "Die Gerber-Datei enthält keine Formen.", "Le fichier Gerber ne contient aucune forme."]),
    ("Il file Gerber è vuoto.", ["The Gerber file is empty.", "El archivo Gerber está vacío.", "Die Gerber-Datei ist leer.", "Le fichier Gerber est vide."]),
    ("Il file HPGL non contiene tracciati.", ["The HPGL file has no paths.", "El archivo HPGL no contiene trazados.", "Die HPGL-Datei enthält keine Pfade.", "Le fichier HPGL ne contient aucun tracé."]),
    ("Il file OFF non è valido.", ["The OFF file is not valid.", "El archivo OFF no es válido.", "Die OFF-Datei ist ungültig.", "Le fichier OFF n'est pas valide."]),
    ("Il file PLY non è valido.", ["The PLY file is not valid.", "El archivo PLY no es válido.", "Die PLY-Datei ist ungültig.", "Le fichier PLY n'est pas valide."]),
    ("Il file RD non contiene tagli.", ["The RD file has no cuts.", "El archivo RD no contiene cortes.", "Die RD-Datei enthält keine Schnitte.", "Le fichier RD ne contient aucune coupe."]),
    ("Il file RD è vuoto.", ["The RD file is empty.", "El archivo RD está vacío.", "Die RD-Datei ist leer.", "Le fichier RD est vide."]),
    ("Il file RLD è vuoto o danneggiato.", ["The RLD file is empty or damaged.", "El archivo RLD está vacío o dañado.", "Die RLD-Datei ist leer oder beschädigt.", "Le fichier RLD est vide ou endommagé."]),
    ("Il file SignCut non contiene tracciati.", ["The SignCut file has no paths.", "El archivo SignCut no contiene trazados.", "Die SignCut-Datei enthält keine Pfade.", "Le fichier SignCut ne contient aucun tracé."]),
    ("Il file SignCut non è leggibile (formato non riconosciuto).", ["The SignCut file is not readable (unrecognized format).", "El archivo SignCut no es legible (formato no reconocido).", "Die SignCut-Datei ist nicht lesbar (Format nicht erkannt).", "Le fichier SignCut est illisible (format non reconnu)."]),
    ("Il file di foratura non contiene fori.", ["The drill file has no holes.", "El archivo de taladrado no contiene agujeros.", "Die Bohrdatei enthält keine Löcher.", "Le fichier de perçage ne contient aucun trou."]),
    ("Il file non contiene tracciati vettoriali utilizzabili.", ["The file has no usable vector paths.", "El archivo no contiene trazados vectoriales utilizables.", "Die Datei enthält keine verwendbaren Vektorpfade.", "Le fichier ne contient aucun tracé vectoriel utilisable."]),
    ("Il file non esiste più: {}", ["The file no longer exists: {}", "El archivo ya no existe: {}", "Die Datei existiert nicht mehr: {}", "Le fichier n'existe plus : {}"]),
    ("Il file non sembra un PDF né un file Illustrator.", ["The file doesn't look like a PDF or an Illustrator file.", "El archivo no parece un PDF ni un archivo de Illustrator.", "Die Datei sieht weder wie ein PDF noch wie eine Illustrator-Datei aus.", "Le fichier ne ressemble ni à un PDF ni à un fichier Illustrator."]),
    ("Il file non è un disegno SignCut.", ["The file is not a SignCut drawing.", "El archivo no es un dibujo de SignCut.", "Die Datei ist keine SignCut-Zeichnung.", "Le fichier n'est pas un dessin SignCut."]),
    ("Il file non è un progetto LightBurn.", ["The file is not a LightBurn project.", "El archivo no es un proyecto de LightBurn.", "Die Datei ist kein LightBurn-Projekt.", "Le fichier n'est pas un projet LightBurn."]),
    ("Il modello 3D non contiene triangoli.", ["The 3D model has no triangles.", "El modelo 3D no contiene triángulos.", "Das 3D-Modell enthält keine Dreiecke.", "Le modèle 3D ne contient aucun triangle."]),
    ("Il progetto non contiene forme.", ["The project has no shapes.", "El proyecto no contiene formas.", "Das Projekt enthält keine Formen.", "Le projet ne contient aucune forme."]),
    ("Il progetto non è leggibile", ["The project is not readable", "El proyecto no es legible", "Das Projekt ist nicht lesbar", "Le projet est illisible"]),
    ("Il tracciato è troppo corto per il testo.", ["The path is too short for the text.", "El trazado es demasiado corto para el texto.", "Der Pfad ist zu kurz für den Text.", "Le tracé est trop court pour le texte."]),
    ("Immagine regolata", ["Image adjusted", "Imagen ajustada", "Bild angepasst", "Image ajustée"]),
    ("Immagine ritagliata", ["Image cropped", "Imagen recortada", "Bild zugeschnitten", "Image recadrée"]),
    ("Immagine sostituita", ["Image replaced", "Imagen reemplazada", "Bild ersetzt", "Image remplacée"]),
    ("Immagine tracciata: {} contorni", ["Image traced: {} outlines", "Imagen vectorizada: {} contornos", "Bild nachgezeichnet: {} Umrisse", "Image vectorisée : {} contours"]),
    ("Immagine troppo grande da elaborare.", ["Image too large to process.", "Imagen demasiado grande para procesar.", "Bild zu groß zum Verarbeiten.", "Image trop grande à traiter."]),
    ("Immagini", ["Images", "Imágenes", "Bilder", "Images"]),
    ("Immagini tracciate: {}", ["Images traced: {}", "Imágenes vectorizadas: {}", "Bilder nachgezeichnet: {}", "Images vectorisées : {}"]),
    ("Importa livelli nascosti da file IA", ["Import hidden layers from AI files", "Importar capas ocultas de archivos AI", "Ausgeblendete Ebenen aus AI-Dateien importieren", "Importer les calques masqués des fichiers AI"]),
    ("Importa pacchetto", ["Import bundle", "Importar paquete", "Paket importieren", "Importer le paquet"]),
    ("Importa preferenze", ["Import preferences", "Importar preferencias", "Einstellungen importieren", "Importer les préférences"]),
    ("Importazione non riuscita: {}", ["Import failed: {}", "Importación fallida: {}", "Import fehlgeschlagen: {}", "Échec de l'import : {}"]),
    ("Impossibile aprire una nuova finestra: {}", ["Could not open a new window: {}", "No se pudo abrir una ventana nueva: {}", "Neues Fenster konnte nicht geöffnet werden: {}", "Impossible d'ouvrir une nouvelle fenêtre : {}"]),
    ("Impossibile caricare la libreria ({})", ["Could not load the library ({})", "No se pudo cargar la biblioteca ({})", "Bibliothek konnte nicht geladen werden ({})", "Impossible de charger la bibliothèque ({})"]),
    ("Impossibile salvare la libreria: {}", ["Could not save the library: {}", "No se pudo guardar la biblioteca: {}", "Bibliothek konnte nicht gespeichert werden: {}", "Impossible d'enregistrer la bibliothèque : {}"]),
    ("Imposta la frequenza di fotogrammi della finestra di anteprima per limitare la CPU", ["Set the preview window frame rate to limit CPU use", "Ajusta la frecuencia de fotogramas de la vista previa para limitar la CPU", "Bildrate des Vorschaufensters festlegen, um die CPU zu schonen", "Régler la fréquence d'images de l'aperçu pour limiter le processeur"]),
    ("Imposta percorso Font SHX", ["Set SHX font path", "Fijar ruta de fuentes SHX", "SHX-Schriftpfad festlegen", "Définir le chemin des polices SHX"]),
    ("Imposta prima il primo target", ["Set the first target first", "Fija primero el primer objetivo", "Zuerst das erste Ziel setzen", "Définissez d'abord la première cible"]),
    ("Imposta prima posizione target", ["Set first target position", "Fijar primera posición de objetivo", "Erste Zielposition setzen", "Définir la première position cible"]),
    ("Imposta primo target", ["Set first target", "Fijar primer objetivo", "Erstes Ziel setzen", "Définir la première cible"]),
    ("Imposta seconda posizione target", ["Set second target position", "Fijar segunda posición de objetivo", "Zweite Zielposition setzen", "Définir la deuxième position cible"]),
    ("Imposta secondo target", ["Set second target", "Fijar segundo objetivo", "Zweites Ziel setzen", "Définir la deuxième cible"]),
    ("Impostazione rotazione", ["Rotary setup", "Configuración rotativa", "Drehachsen-Einrichtung", "Configuration rotative"]),
    ("Impostazioni della periferica per {}", ["Device settings for {}", "Ajustes del dispositivo para {}", "Geräteeinstellungen für {}", "Réglages de l'appareil pour {}"]),
    ("Impostazioni della simulazione", ["Simulation settings", "Ajustes de simulación", "Simulationseinstellungen", "Réglages de simulation"]),
    ("Impostazioni di esportazione DXF", ["DXF export settings", "Ajustes de exportación DXF", "DXF-Exporteinstellungen", "Réglages d'export DXF"]),
    ("Impostazioni di importazione DXF", ["DXF import settings", "Ajustes de importación DXF", "DXF-Importeinstellungen", "Réglages d'import DXF"]),
    ("Impostazioni di importazione SVG", ["SVG import settings", "Ajustes de importación SVG", "SVG-Importeinstellungen", "Réglages d'import SVG"]),
    ("Impostazioni di importazione generali", ["General import settings", "Ajustes generales de importación", "Allgemeine Importeinstellungen", "Réglages généraux d'import"]),
    ("Impostazioni di output", ["Output settings", "Ajustes de salida", "Ausgabeeinstellungen", "Réglages de sortie"]),
    ("Impostazioni di stampa", ["Print settings", "Ajustes de impresión", "Druckeinstellungen", "Réglages d'impression"]),
    ("Impostazioni editor", ["Editor settings", "Ajustes del editor", "Editor-Einstellungen", "Réglages de l'éditeur"]),
    ("Impostazioni periferica", ["Device settings", "Ajustes del dispositivo", "Geräteeinstellungen", "Réglages de l'appareil"]),
    ("Impostazioni predefinite della telecamera", ["Default camera settings", "Ajustes predeterminados de la cámara", "Standard-Kameraeinstellungen", "Réglages par défaut de la caméra"]),
    ("Impostazioni testo", ["Text settings", "Ajustes de texto", "Texteinstellungen", "Réglages du texte"]),
    ("Impostazioni «{} — {}» assegnate al livello {}", ["Settings «{} — {}» assigned to layer {}", "Ajustes «{} — {}» asignados a la capa {}", "Einstellungen «{} — {}» Ebene {} zugewiesen", "Réglages «{} — {}» attribués au calque {}"]),
    ("In attesa della password…", ["Waiting for the password…", "Esperando la contraseña…", "Warte auf das Passwort…", "En attente du mot de passe…"]),
    ("In breve: cosa succede?", ["In short: what happens?", "En resumen: ¿qué ocurre?", "Kurz gesagt: was passiert?", "En bref : que se passe-t-il ?"]),
    ("In pausa", ["Paused", "En pausa", "Pausiert", "En pause"]),
    ("Includi le informazioni sul sistema", ["Include system information", "Incluir información del sistema", "Systeminformationen einschließen", "Inclure les informations système"]),
    ("Incolla in posizione", ["Paste in place", "Pegar en el sitio", "An Ort und Stelle einfügen", "Coller sur place"]),
    ("Incorporamento", ["Nesting", "Anidado", "Verschachteln", "Imbrication"]),
    ("Incorporamento fatto: {} oggetti", ["Nesting done: {} objects", "Anidado hecho: {} objetos", "Verschachtelung fertig: {} Objekte", "Imbrication terminée : {} objets"]),
    ("Incrementi spostamento forma", ["Shape nudge increments", "Incrementos de desplazamiento de formas", "Schrittweiten für Formverschiebung", "Incréments de déplacement des formes"]),
    ("Incremento", ["Increment", "Incremento", "Schrittweite", "Incrément"]),
    ("Indietro", ["Back", "Atrás", "Zurück", "Retour"]),
    ("Indietro di {} · {} forme", ["Back {} · {} shapes", "Atrás {} · {} formas", "{} zurück · {} Formen", "Retour de {} · {} formes"]),
    ("Indirizzo", ["Address", "Dirección", "Adresse", "Adresse"]),
    ("Ingrandisci / Riduci", ["Zoom in / out", "Acercar / Alejar", "Vergrößern / Verkleinern", "Zoom avant / arrière"]),
    ("Inizia sempre da Home", ["Always start from Home", "Empezar siempre desde Inicio", "Immer auf der Startseite beginnen", "Toujours commencer par l'accueil"]),
    ("Inizio", ["Start", "Inicio", "Start", "Début"]),
    ("Inserisci il contenuto del codice", ["Enter the code content", "Introduce el contenido del código", "Code-Inhalt eingeben", "Saisissez le contenu du code"]),
    ("Intersezione booleana", ["Boolean intersection", "Intersección booleana", "Boolesche Schnittmenge", "Intersection booléenne"]),
    ("Intervallo di salvataggio automatico (minuti):", ["Auto-save interval (minutes):", "Intervalo de guardado automático (minutos):", "Intervall für automatisches Speichern (Minuten):", "Intervalle d'enregistrement automatique (minutes) :"]),
    ("Inverti direzione forma", ["Reverse shape direction", "Invertir dirección de la forma", "Formrichtung umkehren", "Inverser le sens de la forme"]),
    ("Inverti il senso dello zoom della rotellina del mouse", ["Invert mouse wheel zoom direction", "Invertir el sentido del zoom de la rueda del ratón", "Zoomrichtung des Mausrads umkehren", "Inverser le sens du zoom de la molette"]),
    ("Inverti selezione", ["Invert selection", "Invertir selección", "Auswahl umkehren", "Inverser la sélection"]),
    ("Invia dati di utilizzo anonimi", ["Send anonymous usage data", "Enviar datos de uso anónimos", "Anonyme Nutzungsdaten senden", "Envoyer des données d'utilisation anonymes"]),
    ("Invio in corso…", ["Sending…", "Enviando…", "Wird gesendet…", "Envoi en cours…"]),
    ("Invio non riuscito: {}", ["Sending failed: {}", "Envío fallido: {}", "Senden fehlgeschlagen: {}", "Échec de l'envoi : {}"]),
    ("La forma indicata è raggruppata: separala prima di ritagliare", ["The chosen shape is grouped: ungroup it before trimming", "La forma indicada está agrupada: desagrúpala antes de recortar", "Die gewählte Form ist gruppiert: Gruppierung vor dem Trimmen aufheben", "La forme indiquée est groupée : dissociez-la avant de rogner"]),
    ("La mia libreria", ["My library", "Mi biblioteca", "Meine Bibliothek", "Ma bibliothèque"]),
    ("La porta {} è occupata: chiudi gli altri programmi che usano il laser (LightBurn, LaserGRBL…).", ["Port {} is busy: close other programs using the laser (LightBurn, LaserGRBL…).", "El puerto {} está ocupado: cierra los otros programas que usan el láser (LightBurn, LaserGRBL…).", "Port {} ist belegt: schließe andere Programme, die den Laser nutzen (LightBurn, LaserGRBL…).", "Le port {} est occupé : fermez les autres programmes qui utilisent le laser (LightBurn, LaserGRBL…)."]),
    ("Larghezza fessura attuale", ["Current slot width", "Ancho actual de la ranura", "Aktuelle Schlitzbreite", "Largeur actuelle de la fente"]),
    ("Larghezza impulso linguetta (mm)", ["Tab pulse width (mm)", "Ancho de pulso de pestaña (mm)", "Haltesteg-Pulsbreite (mm)", "Largeur d'impulsion d'attache (mm)"]),
    ("Larghezza linea (mm)", ["Line width (mm)", "Ancho de línea (mm)", "Linienbreite (mm)", "Largeur de ligne (mm)"]),
    ("Laser 1", ["Laser 1", "Láser 1", "Laser 1", "Laser 1"]),
    ("Laser 1 è a fibra", ["Laser 1 is fiber", "El láser 1 es de fibra", "Laser 1 ist Faser", "Le laser 1 est à fibre"]),
    ("Laser 1 è un tubo RF", ["Laser 1 is an RF tube", "El láser 1 es un tubo RF", "Laser 1 ist eine RF-Röhre", "Le laser 1 est un tube RF"]),
    ("Laser 2", ["Laser 2", "Láser 2", "Laser 2", "Laser 2"]),
    ("Laser 2 è a fibra", ["Laser 2 is fiber", "El láser 2 es de fibra", "Laser 2 ist Faser", "Le laser 2 est à fibre"]),
    ("Laser 2 è un tubo RF", ["Laser 2 is an RF tube", "El láser 2 es un tubo RF", "Laser 2 ist eine RF-Röhre", "Le laser 2 est un tube RF"]),
    ("Laser non accessibile", ["Laser not accessible", "Láser no accesible", "Laser nicht zugänglich", "Laser inaccessible"]),
    ("Libreria", ["Library", "Biblioteca", "Bibliothek", "Bibliothèque"]),
    ("Libreria caricata: {} voci", ["Library loaded: {} entries", "Biblioteca cargada: {} entradas", "Bibliothek geladen: {} Einträge", "Bibliothèque chargée : {} entrées"]),
    ("Libreria dei materiali", ["Material library", "Biblioteca de materiales", "Materialbibliothek", "Bibliothèque de matériaux"]),
    ("Libreria dei materiali RayEtch", ["RayEtch material library", "Biblioteca de materiales de RayEtch", "RayEtch-Materialbibliothek", "Bibliothèque de matériaux RayEtch"]),
    ("Libreria dei materiali salvata.", ["Material library saved.", "Biblioteca de materiales guardada.", "Materialbibliothek gespeichert.", "Bibliothèque de matériaux enregistrée."]),
    ("Libreria vuota: seleziona un livello e premi «Crea nuovo da livello».", ["Library empty: select a layer and press «Create new from layer».", "Biblioteca vacía: selecciona una capa y pulsa «Crear nuevo desde capa».", "Bibliothek leer: Ebene wählen und «Neu aus Ebene erstellen» drücken.", "Bibliothèque vide : sélectionnez un calque et appuyez sur «Créer depuis le calque»."]),
    ("Librerie dei materiali", ["Material libraries", "Bibliotecas de materiales", "Materialbibliotheken", "Bibliothèques de matériaux"]),
    ("Limita la frequenza di fotogrammi di anteprima:", ["Limit preview frame rate:", "Limitar la frecuencia de fotogramas de la vista previa:", "Bildrate der Vorschau begrenzen:", "Limiter la fréquence d'images de l'aperçu :"]),
    ("Linux non permette a RayEtch di usare la porta del laser ({}).", ["Linux does not let RayEtch use the laser's port ({}).", "Linux no permite a RayEtch usar el puerto del láser ({}).", "Linux erlaubt RayEtch nicht, den Port des Lasers zu verwenden ({}).", "Linux ne permet pas à RayEtch d'utiliser le port du laser ({})."]),
    ("Lista di controllo lavori", ["Job checklist", "Lista de control de trabajos", "Auftrags-Checkliste", "Liste de contrôle des travaux"]),
    ("Livello selezionato: {}", ["Selected layer: {}", "Capa seleccionada: {}", "Gewählte Ebene: {}", "Calque sélectionné : {}"]),
    ("Livello {} collegato a «{} — {}»", ["Layer {} linked to «{} — {}»", "Capa {} vinculada a «{} — {}»", "Ebene {} verknüpft mit «{} — {}»", "Calque {} lié à «{} — {}»"]),
    ("Lo schermo è piccolo ({} × {}): alcuni pannelli potrebbero non entrare. Prova a ridurre la dimensione del font o delle icone nelle Impostazioni.", ["The screen is small ({} × {}): some panels may not fit. Try reducing the font or icon size in Settings.", "La pantalla es pequeña ({} × {}): algunos paneles podrían no caber. Prueba a reducir el tamaño de la fuente o de los iconos en Ajustes.", "Der Bildschirm ist klein ({} × {}): einige Bereiche passen evtl. nicht. Verkleinere Schrift oder Symbole in den Einstellungen.", "L'écran est petit ({} × {}) : certains panneaux pourraient ne pas tenir. Essayez de réduire la taille de la police ou des icônes dans les Réglages."]),
    ("Luminosità", ["Brightness", "Brillo", "Helligkeit", "Luminosité"]),
    ("Mandrino", ["Chuck", "Mandril", "Spannfutter", "Mandrin"]),
    ("Margine dal bordo", ["Edge margin", "Margen del borde", "Randabstand", "Marge du bord"]),
    ("Maschera applicata", ["Mask applied", "Máscara aplicada", "Maske angewendet", "Masque appliqué"]),
    ("Materiale", ["Material", "Material", "Material", "Matériau"]),
    ("Matrice circolare", ["Circular array", "Matriz circular", "Kreisförmige Anordnung", "Matrice circulaire"]),
    ("Migliore", ["Best", "Mejor", "Beste", "Meilleure"]),
    ("Millimetri", ["Millimetres", "Milímetros", "Millimeter", "Millimètres"]),
    ("Misura da", ["Measure from", "Medir desde", "Messen von", "Mesurer depuis"]),
    ("Modalità di input", ["Input mode", "Modo de entrada", "Eingabemodus", "Mode de saisie"]),
    ("Modalità fotocamera predefinita:", ["Default camera mode:", "Modo de cámara predeterminado:", "Standard-Kameramodus:", "Mode de caméra par défaut :"]),
    ("Modalità principiante (interfaccia più semplice)", ["Beginner mode (simpler interface)", "Modo principiante (interfaz más sencilla)", "Anfängermodus (einfachere Oberfläche)", "Mode débutant (interface plus simple)"]),
    ("Modelli recenti", ["Recent templates", "Plantillas recientes", "Zuletzt verwendete Vorlagen", "Modèles récents"]),
    ("Modello RayEtch", ["RayEtch template", "Plantilla de RayEtch", "RayEtch-Vorlage", "Modèle RayEtch"]),
    ("Modello salvato: {}", ["Template saved: {}", "Plantilla guardada: {}", "Vorlage gespeichert: {}", "Modèle enregistré : {}"]),
    ("Modifica descrizione", ["Edit description", "Editar descripción", "Beschreibung bearbeiten", "Modifier la description"]),
    ("Modifica le impostazioni di taglio di questa voce", ["Edit this entry's cut settings", "Editar los ajustes de corte de esta entrada", "Schnitteinstellungen dieses Eintrags bearbeiten", "Modifier les réglages de coupe de cette entrée"]),
    ("Modifica materiale, spessore e descrizione di questa voce", ["Edit this entry's material, thickness and description", "Editar material, espesor y descripción de esta entrada", "Material, Stärke und Beschreibung dieses Eintrags bearbeiten", "Modifier le matériau, l'épaisseur et la description de cette entrée"]),
    ("Modifica nodi", ["Edit nodes", "Editar nodos", "Knoten bearbeiten", "Modifier les nœuds"]),
    ("Modifica nodi: trascina un nodo · doppio clic sul contorno aggiunge un nodo · Canc lo elimina", ["Edit nodes: drag a node · double-click the outline adds a node · Delete removes it", "Editar nodos: arrastra un nodo · doble clic en el contorno añade un nodo · Supr lo elimina", "Knoten bearbeiten: Knoten ziehen · Doppelklick auf den Umriss fügt einen Knoten hinzu · Entf löscht ihn", "Modifier les nœuds : faites glisser un nœud · un double-clic sur le contour ajoute un nœud · Suppr le supprime"]),
    ("Modifica taglio", ["Edit cut", "Editar corte", "Schnitt bearbeiten", "Modifier la coupe"]),
    ("Modifica tasti di scelta rapida", ["Edit shortcuts", "Editar atajos de teclado", "Tastenkürzel bearbeiten", "Modifier les raccourcis"]),
    ("Modifica testo", ["Edit text", "Editar texto", "Text bearbeiten", "Modifier le texte"]),
    ("Mostra abilitazione correzione cilindro sulla finestra principale", ["Show cylinder correction toggle in the main window", "Mostrar activación de corrección de cilindro en la ventana principal", "Zylinderkorrektur-Schalter im Hauptfenster anzeigen", "Afficher l'activation de la correction de cylindre dans la fenêtre principale"]),
    ("Mostra abilitazione unità rotante nella finestra principale", ["Show rotary toggle in the main window", "Mostrar activación del rotativo en la ventana principal", "Drehachsen-Schalter im Hauptfenster anzeigen", "Afficher l'activation du rotatif dans la fenêtre principale"]),
    ("Mostra cursore linea a schermo intero", ["Show full-screen line cursor", "Mostrar cursor de líneas a pantalla completa", "Vollbild-Linienzeiger anzeigen", "Afficher le curseur en lignes plein écran"]),
    ("Mostra etichette pulsanti tavolozza", ["Show palette button labels", "Mostrar etiquetas de los botones de la paleta", "Beschriftungen der Palettenschaltflächen anzeigen", "Afficher les libellés des boutons de palette"]),
    ("Mostra forme nel livello corrente", ["Show shapes on current layer", "Mostrar formas de la capa actual", "Formen der aktuellen Ebene anzeigen", "Afficher les formes du calque actuel"]),
    ("Mostra le linguette di selezione delle pagine", ["Show page selection tabs", "Mostrar pestañas de selección de página", "Seitenauswahl-Reiter anzeigen", "Afficher les onglets de sélection des pages"]),
    ("Mostra note", ["Show notes", "Mostrar notas", "Notizen anzeigen", "Afficher les notes"]),
    ("Mostra testo", ["Show text", "Mostrar texto", "Text anzeigen", "Afficher le texte"]),
    ("Mostrato nel titolo della finestra di RayEtch", ["Shown in the RayEtch window title", "Se muestra en el título de la ventana de RayEtch", "Wird im Titel des RayEtch-Fensters angezeigt", "Affiché dans le titre de la fenêtre RayEtch"]),
    ("Nessun file caricato", ["No file loaded", "Ningún archivo cargado", "Keine Datei geladen", "Aucun fichier chargé"]),
    ("Nessun percorso di taglio: controlla che il livello sia attivo.", ["No cut path: check that the layer is enabled.", "Ningún trazado de corte: comprueba que la capa esté activa.", "Kein Schnittpfad: prüfe, ob die Ebene aktiv ist.", "Aucun tracé de coupe : vérifiez que le calque est actif."]),
    ("Nessun percorso font SHX configurato", ["No SHX font path set", "Ninguna ruta de fuentes SHX configurada", "Kein SHX-Schriftpfad festgelegt", "Aucun chemin de police SHX configuré"]),
    ("Nessuna", ["None", "Ninguna", "Keine", "Aucune"]),
    ("Nessuna forma da raggruppare automaticamente.", ["No shapes to auto-group.", "No hay formas para agrupar automáticamente.", "Keine Formen zum automatischen Gruppieren.", "Aucune forme à grouper automatiquement."]),
    ("Nessuna forma duplicata trovata", ["No duplicate shapes found", "No se encontraron formas duplicadas", "Keine doppelten Formen gefunden", "Aucune forme en double trouvée"]),
    ("Nessuna libreria selezionata", ["No library selected", "Ninguna biblioteca seleccionada", "Keine Bibliothek ausgewählt", "Aucune bibliothèque sélectionnée"]),
    ("Nessuna libreria: seleziona un livello nella finestra Tagli / Livelli e premi «Crea nuovo da livello» (la libreria si crea da sola), oppure usa «Gestisci libreria».", ["No library: select a layer in the Cuts / Layers window and press «Create new from layer» (the library is created automatically), or use «Manage library».", "Ninguna biblioteca: selecciona una capa en la ventana Cortes / Capas y pulsa «Crear nuevo desde capa» (la biblioteca se crea sola), o usa «Gestionar biblioteca».", "Keine Bibliothek: wähle eine Ebene im Fenster Schnitte / Ebenen und drücke «Neu aus Ebene erstellen» (die Bibliothek wird automatisch erstellt), oder nutze «Bibliothek verwalten».", "Aucune bibliothèque : sélectionnez un calque dans la fenêtre Coupes / Calques et appuyez sur «Créer depuis le calque» (la bibliothèque se crée toute seule), ou utilisez «Gérer la bibliothèque»."]),
    ("Nessuna rotazione", ["No rotation", "Sin rotación", "Keine Drehung", "Aucune rotation"]),
    ("Nessuna telecamera trovata.", ["No camera found.", "No se encontró ninguna cámara.", "Keine Kamera gefunden.", "Aucune caméra trouvée."]),
    ("Nessuno spessore", ["No thickness", "Sin espesor", "Keine Stärke", "Aucune épaisseur"]),
    ("Niente da saldare: servono forme chiuse.", ["Nothing to weld: closed shapes are needed.", "Nada que soldar: se necesitan formas cerradas.", "Nichts zu verschweißen: geschlossene Formen nötig.", "Rien à souder : des formes fermées sont nécessaires."]),
    ("Niente da tracciare con questa soglia.", ["Nothing to trace with this threshold.", "Nada que vectorizar con este umbral.", "Bei diesem Schwellenwert nichts nachzuzeichnen.", "Rien à vectoriser avec ce seuil."]),
    ("Nome Laser 1", ["Laser 1 name", "Nombre del láser 1", "Name Laser 1", "Nom du laser 1"]),
    ("Nome Laser 2", ["Laser 2 name", "Nombre del láser 2", "Name Laser 2", "Nom du laser 2"]),
    ("Nome del materiale da tagliare (multistrato di betulla, acrilico, ecc..)", ["Name of the material to cut (birch plywood, acrylic, etc.)", "Nombre del material a cortar (contrachapado de abedul, acrílico, etc.)", "Name des zu schneidenden Materials (Birkensperrholz, Acryl usw.)", "Nom du matériau à couper (contreplaqué de bouleau, acrylique, etc.)"]),
    ("Nome materiale", ["Material name", "Nombre del material", "Materialname", "Nom du matériau"]),
    ("Nome o descrizione mancanti: servono entrambi.", ["Name or description missing: both are needed.", "Falta el nombre o la descripción: se necesitan ambos.", "Name oder Beschreibung fehlt: beides ist nötig.", "Nom ou description manquant : les deux sont nécessaires."]),
    ("Nome rete (SSID)", ["Network name (SSID)", "Nombre de red (SSID)", "Netzwerkname (SSID)", "Nom du réseau (SSID)"]),
    ("Nome:", ["Name:", "Nombre:", "Name:", "Nom :"]),
    ("Non lasciare che il pulsante \"Start\" mantenga il focus sulla tastiera", ["Don't let the \"Start\" button keep keyboard focus", "No dejar que el botón \"Iniciar\" mantenga el foco del teclado", "Die \"Start\"-Taste nicht den Tastaturfokus behalten lassen", "Ne pas laisser le bouton \"Démarrer\" garder le focus clavier"]),
    ("Nota", ["Note", "Nota", "Notiz", "Note"]),
    ("Note", ["Notes", "Notas", "Notizen", "Notes"]),
    ("Note del progetto: materiale, impostazioni, istruzioni…", ["Project notes: material, settings, instructions…", "Notas del proyecto: material, ajustes, instrucciones…", "Projektnotizen: Material, Einstellungen, Anleitungen…", "Notes du projet : matériau, réglages, instructions…"]),
    ("Numero di copie", ["Number of copies", "Número de copias", "Anzahl der Kopien", "Nombre de copies"]),
    ("Numero di porta fisso", ["Fixed port number", "Número de puerto fijo", "Feste Portnummer", "Numéro de port fixe"]),
    ("Numero non valido", ["Invalid number", "Número no válido", "Ungültige Zahl", "Nombre non valide"]),
    ("Nuova finestra", ["New window", "Ventana nueva", "Neues Fenster", "Nouvelle fenêtre"]),
    ("Nuova larghezza", ["New width", "Ancho nuevo", "Neue Breite", "Nouvelle largeur"]),
    ("Offset iniziale", ["Start offset", "Desplazamiento inicial", "Anfangsversatz", "Décalage initial"]),
    ("Offset laser", ["Laser offset", "Desplazamiento del láser", "Laserversatz", "Décalage du laser"]),
    ("Offset variabile:", ["Variable offset:", "Desplazamiento variable:", "Variabler Versatz:", "Décalage variable :"]),
    ("Ogni 45°", ["Every 45°", "Cada 45°", "Alle 45°", "Tous les 45°"]),
    ("Ogni 90°", ["Every 90°", "Cada 90°", "Alle 90°", "Tous les 90°"]),
    ("Ogni tanti minuti, se ci sono modifiche, RayEtch ne salva una copia di sicurezza (0 = mai)", ["Every so many minutes, if there are changes, RayEtch saves a backup copy (0 = never)", "Cada tantos minutos, si hay cambios, RayEtch guarda una copia de seguridad (0 = nunca)", "Alle so viele Minuten speichert RayEtch bei Änderungen eine Sicherungskopie (0 = nie)", "Toutes les X minutes, s'il y a des changements, RayEtch enregistre une copie de sécurité (0 = jamais)"]),
    ("Ok", ["OK", "Aceptar", "OK", "OK"]),
    ("Opzioni Laser 1", ["Laser 1 options", "Opciones del láser 1", "Laser-1-Optionen", "Options du laser 1"]),
    ("Opzioni generali", ["General options", "Opciones generales", "Allgemeine Optionen", "Options générales"]),
    ("Opzioni immagine", ["Image options", "Opciones de imagen", "Bildoptionen", "Options d'image"]),
    ("Orientamenti", ["Orientations", "Orientaciones", "Ausrichtungen", "Orientations"]),
    ("Origine", ["Origin", "Origen", "Ursprung", "Origine"]),
    ("Ottimizza le forme selezionate", ["Optimize selected shapes", "Optimizar las formas seleccionadas", "Gewählte Formen optimieren", "Optimiser les formes sélectionnées"]),
    ("Ottimizzazione", ["Optimization", "Optimización", "Optimierung", "Optimisation"]),
    ("Output allineato ai target senza scalare: rotazione {}°", ["Output aligned to targets without scaling: rotation {}°", "Salida alineada a los objetivos sin escalar: rotación {}°", "Ausgabe ohne Skalierung an Zielen ausgerichtet: Drehung {}°", "Sortie alignée sur les cibles sans mise à l'échelle : rotation {}°"]),
    ("Output allineato ai target: rotazione {}°, scala {}%", ["Output aligned to targets: rotation {}°, scale {}%", "Salida alineada a los objetivos: rotación {}°, escala {}%", "Ausgabe an Zielen ausgerichtet: Drehung {}°, Skalierung {}%", "Sortie alignée sur les cibles : rotation {}°, échelle {} %"]),
    ("Pacchetti", ["Bundles", "Paquetes", "Pakete", "Paquets"]),
    ("Pacchetto RayEtch", ["RayEtch bundle", "Paquete de RayEtch", "RayEtch-Paket", "Paquet RayEtch"]),
    ("Pacchetto esportato ({} file): {}", ["Bundle exported ({} files): {}", "Paquete exportado ({} archivos): {}", "Paket exportiert ({} Dateien): {}", "Paquet exporté ({} fichiers) : {}"]),
    ("Pacchetto importato ({} file). Alcune impostazioni si applicano al prossimo avvio.", ["Bundle imported ({} files). Some settings apply at the next start.", "Paquete importado ({} archivos). Algunos ajustes se aplican al próximo inicio.", "Paket importiert ({} Dateien). Einige Einstellungen gelten ab dem nächsten Start.", "Paquet importé ({} fichiers). Certains réglages s'appliquent au prochain démarrage."]),
    ("Passa alla modalità Seleziona dopo aver disegnato una forma", ["Switch to Select mode after drawing a shape", "Cambiar al modo Seleccionar tras dibujar una forma", "Nach dem Zeichnen einer Form in den Auswahlmodus wechseln", "Passer en mode Sélection après avoir dessiné une forme"]),
    ("Passi per riprodurlo", ["Steps to reproduce", "Pasos para reproducirlo", "Schritte zum Nachstellen", "Étapes pour le reproduire"]),
    ("Passo", ["Step", "Paso", "Schritt", "Pas"]),
    ("Passo successivo +{}", ["Next step +{}", "Paso siguiente +{}", "Nächster Schritt +{}", "Étape suivante +{}"]),
    ("Password", ["Password", "Contraseña", "Passwort", "Mot de passe"]),
    ("Percorso di taglio generato", ["Cut path generated", "Trazado de corte generado", "Schnittpfad erzeugt", "Tracé de coupe généré"]),
    ("Pollici", ["Inches", "Pulgadas", "Zoll", "Pouces"]),
    ("Porta in primo piano", ["Bring to front", "Traer al frente", "Nach vorne bringen", "Mettre au premier plan"]),
    ("Porta in secondo piano", ["Send to back", "Enviar al fondo", "Nach hinten stellen", "Mettre à l'arrière-plan"]),
    ("Posizione laser: X {}  Y {}", ["Laser position: X {}  Y {}", "Posición del láser: X {}  Y {}", "Laserposition: X {}  Y {}", "Position du laser : X {}  Y {}"]),
    ("Potenza Fuoco (%)", ["Fire power (%)", "Potencia de disparo (%)", "Feuerleistung (%)", "Puissance de tir (%)"]),
    ("Precisione angolo:", ["Corner precision:", "Precisión de esquina:", "Eckengenauigkeit:", "Précision des angles :"]),
    ("Precisione importazione da formato HPGL/PLT", ["HPGL/PLT import precision", "Precisión de importación HPGL/PLT", "HPGL/PLT-Importgenauigkeit", "Précision d'import HPGL/PLT"]),
    ("Preferenze", ["Preferences", "Preferencias", "Einstellungen", "Préférences"]),
    ("Preferenze caricate da {}", ["Preferences loaded from {}", "Preferencias cargadas desde {}", "Einstellungen geladen aus {}", "Préférences chargées depuis {}"]),
    ("Preferenze esportate in {}", ["Preferences exported to {}", "Preferencias exportadas a {}", "Einstellungen exportiert nach {}", "Préférences exportées vers {}"]),
    ("Premi il pulsante: il sistema chiede una volta la password di amministratore e da quel momento RayEtch può usare i laser USB, senza comandi e senza uscire dalla sessione.", ["Press the button: the system asks once for the administrator password and from then on RayEtch can use USB lasers, with no commands and without logging out.", "Pulsa el botón: el sistema pide una vez la contraseña de administrador y desde entonces RayEtch puede usar los láseres USB, sin comandos y sin cerrar sesión.", "Drücke die Schaltfläche: das System fragt einmal nach dem Administratorpasswort, danach kann RayEtch USB-Laser verwenden, ohne Befehle und ohne Abmelden.", "Appuyez sur le bouton : le système demande une fois le mot de passe administrateur et dès lors RayEtch peut utiliser les lasers USB, sans commandes et sans fermer la session."]),
    ("Prima di avviare", ["Before starting", "Antes de iniciar", "Vor dem Start", "Avant de démarrer"]),
    ("Prima di ogni Avvia, chiede di spuntare ogni voce della lista", ["Before each Start, asks to tick every item on the list", "Antes de cada Iniciar, pide marcar cada elemento de la lista", "Vor jedem Start muss jeder Punkt der Liste abgehakt werden", "Avant chaque Démarrer, demande de cocher chaque élément de la liste"]),
    ("Primo target impostato: ora seleziona il secondo target e sposta il laser sul suo centro", ["First target set: now select the second target and move the laser to its centre", "Primer objetivo fijado: ahora selecciona el segundo objetivo y mueve el láser a su centro", "Erstes Ziel gesetzt: wähle jetzt das zweite Ziel und fahre den Laser auf seine Mitte", "Première cible définie : sélectionnez maintenant la deuxième cible et amenez le laser sur son centre"]),
    ("Procedura guidata Stampa e taglia", ["Print and cut wizard", "Asistente de Imprimir y cortar", "Assistent Drucken und Schneiden", "Assistant Imprimer et découper"]),
    ("Progetti recenti", ["Recent projects", "Proyectos recientes", "Zuletzt verwendete Projekte", "Projets récents"]),
    ("Proprietà codice a barre", ["Barcode properties", "Propiedades del código de barras", "Barcode-Eigenschaften", "Propriétés du code-barres"]),
    ("Prova", ["Test", "Probar", "Testen", "Tester"]),
    ("Qualità della curva", ["Curve quality", "Calidad de curva", "Kurvenqualität", "Qualité des courbes"]),
    ("Questa funzione può dare accesso a siti o servizi di terze parti gestiti in modo indipendente da RayEtch. RayEtch non controlla e non è responsabile della disponibilità, dei contenuti, del funzionamento, della sicurezza, della privacy, delle transazioni o di qualsiasi operazione di tali siti.", ["This feature may give access to third-party websites or services operated independently from RayEtch. RayEtch does not control and is not responsible for the availability, content, functionality, security, privacy, transactions or any operations of such websites.", "Esta función puede dar acceso a sitios o servicios de terceros gestionados de forma independiente de RayEtch. RayEtch no controla ni es responsable de la disponibilidad, el contenido, el funcionamiento, la seguridad, la privacidad, las transacciones ni ninguna operación de dichos sitios.", "Diese Funktion kann Zugang zu Websites oder Diensten Dritter geben, die unabhängig von RayEtch betrieben werden. RayEtch kontrolliert diese nicht und ist nicht verantwortlich für Verfügbarkeit, Inhalte, Funktion, Sicherheit, Datenschutz, Transaktionen oder sonstige Vorgänge dieser Websites.", "Cette fonction peut donner accès à des sites ou services tiers exploités indépendamment de RayEtch. RayEtch ne contrôle pas et n'est pas responsable de la disponibilité, du contenu, du fonctionnement, de la sécurité, de la confidentialité, des transactions ni d'aucune opération de ces sites."]),
    ("Questa versione non ha il servizio di invio: «Invia» apre GitHub con il testo già scritto (lì serve un account).", ["This version has no sending service: «Send» opens GitHub with the text already written (an account is needed there).", "Esta versión no tiene servicio de envío: «Enviar» abre GitHub con el texto ya escrito (allí hace falta una cuenta).", "Diese Version hat keinen Sendedienst: «Senden» öffnet GitHub mit dem bereits geschriebenen Text (dort ist ein Konto nötig).", "Cette version n'a pas de service d'envoi : «Envoyer» ouvre GitHub avec le texte déjà rédigé (un compte y est nécessaire)."]),
    ("Queste impostazioni servono per regolare i tempi di anteprima / simulazione.\nNon influiscono sul controller.", ["These settings tune the preview / simulation times.\nThey do not affect the controller.", "Estos ajustes sirven para regular los tiempos de vista previa / simulación.\nNo afectan al controlador.", "Diese Einstellungen regeln die Zeiten der Vorschau / Simulation.\nSie wirken sich nicht auf den Controller aus.", "Ces réglages servent à ajuster les durées de l'aperçu / simulation.\nIls n'affectent pas le contrôleur."]),
    ("Raggruppa / Separa", ["Group / Ungroup", "Agrupar / Desagrupar", "Gruppieren / Aufheben", "Grouper / Dissocier"]),
    ("Raggruppa le forme importate", ["Group imported shapes", "Agrupar las formas importadas", "Importierte Formen gruppieren", "Grouper les formes importées"]),
    ("Raggruppamento automatico", ["Auto-group", "Agrupación automática", "Automatisch gruppieren", "Groupement automatique"]),
    ("RayEtch elenca le telecamere ma non mostra ancora la loro immagine sul piano di lavoro.", ["RayEtch lists the cameras but does not yet show their picture on the work area.", "RayEtch enumera las cámaras pero aún no muestra su imagen en el área de trabajo.", "RayEtch listet die Kameras auf, zeigt ihr Bild aber noch nicht im Arbeitsbereich.", "RayEtch liste les caméras mais n'affiche pas encore leur image sur la zone de travail."]),
    ("RayEtch non gestisce ancora le fotocamere: queste impostazioni vengono solo ricordate.", ["RayEtch doesn't handle cameras yet: these settings are only remembered.", "RayEtch aún no gestiona las cámaras: estos ajustes solo se recuerdan.", "RayEtch unterstützt noch keine Kameras: diese Einstellungen werden nur gespeichert.", "RayEtch ne gère pas encore les caméras : ces réglages sont seulement mémorisés."]),
    ("RayEtch non invia dati a nessuno", ["RayEtch sends data to no one", "RayEtch no envía datos a nadie", "RayEtch sendet keine Daten an irgendwen", "RayEtch n'envoie de données à personne"]),
    ("RayEtch su GitHub", ["RayEtch on GitHub", "RayEtch en GitHub", "RayEtch auf GitHub", "RayEtch sur GitHub"]),
    ("Regola Immagine", ["Adjust Image", "Ajustar imagen", "Bild anpassen", "Ajuster l'image"]),
    ("Regola forme", ["Trim shapes", "Recortar formas", "Formen trimmen", "Rogner les formes"]),
    ("Regola immagine", ["Adjust image", "Ajustar imagen", "Bild anpassen", "Ajuster l'image"]),
    ("Regolazione offset di scansione", ["Scanning offset adjustment", "Ajuste de desplazamiento de escaneo", "Scan-Versatzkorrektur", "Réglage du décalage de balayage"]),
    ("Reimposta", ["Reset", "Restablecer", "Zurücksetzen", "Réinitialiser"]),
    ("Reimposta stampa e taglia", ["Reset print and cut", "Restablecer imprimir y cortar", "Drucken und Schneiden zurücksetzen", "Réinitialiser imprimer et découper"]),
    ("Rendering riempito (più lento)", ["Filled rendering (slower)", "Renderizado relleno (más lento)", "Gefüllte Darstellung (langsamer)", "Rendu rempli (plus lent)"]),
    ("Rete nascosta", ["Hidden network", "Red oculta", "Verstecktes Netzwerk", "Réseau masqué"]),
    ("Ricerca in corso…", ["Searching…", "Buscando…", "Suche läuft…", "Recherche en cours…"]),
    ("Ridimensiona le fessure nella selezione", ["Resize slots in selection", "Redimensionar las ranuras de la selección", "Schlitze in der Auswahl anpassen", "Redimensionner les fentes de la sélection"]),
    ("Riduci il movimento (più lento)", ["Reduce motion (slower)", "Reducir movimiento (más lento)", "Bewegung reduzieren (langsamer)", "Réduire les animations (plus lent)"]),
    ("Riduci nodi (tolleranza)", ["Reduce nodes (tolerance)", "Reducir nodos (tolerancia)", "Knoten reduzieren (Toleranz)", "Réduire les nœuds (tolérance)"]),
    ("Righe", ["Rows", "Filas", "Zeilen", "Lignes"]),
    ("Rileva automaticamente le unità, se possibile", ["Detect units automatically if possible", "Detectar las unidades automáticamente si es posible", "Einheiten wenn möglich automatisch erkennen", "Détecter automatiquement les unités si possible"]),
    ("Rilevazione automatica, se possibile", ["Automatic detection, if possible", "Detección automática, si es posible", "Automatische Erkennung, wenn möglich", "Détection automatique, si possible"]),
    ("Rimanente: {}", ["Remaining: {}", "Restante: {}", "Verbleibend: {}", "Restant : {}"]),
    ("Rinomina", ["Rename", "Renombrar", "Umbenennen", "Renommer"]),
    ("Rinomina la libreria dei materiali corrente. Sarà modificato solo il nome visualizzato, non il nome del file.", ["Rename the current material library. Only the displayed name changes, not the file name.", "Renombra la biblioteca de materiales actual. Solo cambia el nombre mostrado, no el del archivo.", "Aktuelle Materialbibliothek umbenennen. Nur der angezeigte Name ändert sich, nicht der Dateiname.", "Renomme la bibliothèque de matériaux actuelle. Seul le nom affiché change, pas le nom du fichier."]),
    ("Riporta Attuale a Inizio", ["Reset Current to Start", "Volver Actual a Inicio", "Aktuell auf Start zurücksetzen", "Ramener Actuel à Début"]),
    ("Ripristina alle impostazioni predefinite...", ["Restore default settings...", "Restaurar ajustes predeterminados...", "Standardeinstellungen wiederherstellen...", "Rétablir les réglages par défaut..."]),
    ("Ritaglia", ["Trim", "Recortar", "Trimmen", "Rogner"]),
    ("Ritaglia immagine", ["Crop image", "Recortar imagen", "Bild zuschneiden", "Recadrer l'image"]),
    ("Rotazione / scala a due punti", ["Two-point rotate / scale", "Rotar / escalar con dos puntos", "Zwei-Punkt-Drehen / Skalieren", "Rotation / échelle à deux points"]),
    ("Rullo", ["Roller", "Rodillo", "Rolle", "Rouleau"]),
    ("Ruota di 90 ° in senso antiorario", ["Rotate 90° counter-clockwise", "Girar 90° en sentido antihorario", "90° gegen den Uhrzeigersinn drehen", "Pivoter de 90° dans le sens antihoraire"]),
    ("Ruota di 90 ° in senso orario", ["Rotate 90° clockwise", "Girar 90° en sentido horario", "90° im Uhrzeigersinn drehen", "Pivoter de 90° dans le sens horaire"]),
    ("Ruota gli oggetti", ["Rotate objects", "Girar los objetos", "Objekte drehen", "Pivoter les objets"]),
    ("Ruota le copie seguendo il percorso", ["Rotate copies along the path", "Girar las copias siguiendo el trazado", "Kopien entlang des Pfads drehen", "Faire pivoter les copies le long du tracé"]),
    ("SVGNest (strumento esterno)", ["SVGNest (external tool)", "SVGNest (herramienta externa)", "SVGNest (externes Werkzeug)", "SVGNest (outil externe)"]),
    ("Salda forme", ["Weld shapes", "Soldar formas", "Formen verschweißen", "Souder les formes"]),
    ("Salva Taglia selezionata / Origine selezione nel progetto", ["Save Cut selected / Selection origin in project", "Guardar Cortar seleccionado / Origen de selección en el proyecto", "Auswahl schneiden / Auswahlursprung im Projekt speichern", "Enregistrer Couper la sélection / Origine de la sélection dans le projet"]),
    ("Salva acquisizione sfondo", ["Save background capture", "Guardar captura de fondo", "Hintergrundaufnahme speichern", "Enregistrer la capture d'arrière-plan"]),
    ("Salva bitmap elaborata", ["Save processed bitmap", "Guardar mapa de bits procesado", "Bearbeitete Bitmap speichern", "Enregistrer le bitmap traité"]),
    ("Salva come Modello", ["Save as Template", "Guardar como plantilla", "Als Vorlage speichern", "Enregistrer comme modèle"]),
    ("Salva con nome", ["Save as", "Guardar como", "Speichern unter", "Enregistrer sous"]),
    ("Salva libreria", ["Save library", "Guardar biblioteca", "Bibliothek speichern", "Enregistrer la bibliothèque"]),
    ("Salva libreria con nome", ["Save library as", "Guardar biblioteca como", "Bibliothek speichern unter", "Enregistrer la bibliothèque sous"]),
    ("Salva lo stato degli interruttori Sposta / Ruota / Scala", ["Save the state of the Move / Rotate / Scale switches", "Guardar el estado de los interruptores Mover / Girar / Escalar", "Zustand der Schalter Verschieben / Drehen / Skalieren speichern", "Enregistrer l'état des interrupteurs Déplacer / Pivoter / Échelle"]),
    ("Salva origine lavoro nel progetto", ["Save job origin in project", "Guardar origen del trabajo en el proyecto", "Auftragsursprung im Projekt speichern", "Enregistrer l'origine du travail dans le projet"]),
    ("Salva registro lavori", ["Save job log", "Guardar registro de trabajos", "Auftragsprotokoll speichern", "Enregistrer le journal des travaux"]),
    ("Sblocca le forme selezionate", ["Unlock selected shapes", "Desbloquear las formas seleccionadas", "Gewählte Formen entsperren", "Déverrouiller les formes sélectionnées"]),
    ("Scala della velocità globale:", ["Global speed scale:", "Escala de velocidad global:", "Globale Geschwindigkeitsskalierung:", "Échelle de vitesse globale :"]),
    ("Scala velocità taglio:", ["Cut speed scale:", "Escala de velocidad de corte:", "Schneidgeschwindigkeits-Skalierung:", "Échelle de vitesse de coupe :"]),
    ("Scaricato {} (non importabile)", ["Downloaded {} (not importable)", "Descargado {} (no importable)", "{} heruntergeladen (nicht importierbar)", "Téléchargé {} (non importable)"]),
    ("Scegli…", ["Choose…", "Elegir…", "Auswählen…", "Choisir…"]),
    ("Schermo / Grafica", ["Display / Graphics", "Pantalla / Gráficos", "Anzeige / Grafik", "Affichage / Graphismes"]),
    ("Scrivi un titolo e una descrizione", ["Write a title and a description", "Escribe un título y una descripción", "Schreibe einen Titel und eine Beschreibung", "Écrivez un titre et une description"]),
    ("Secondo target impostato: scegli Allinea output ai target", ["Second target set: choose Align output to targets", "Segundo objetivo fijado: elige Alinear la salida a los objetivos", "Zweites Ziel gesetzt: wähle Ausgabe an Zielen ausrichten", "Deuxième cible définie : choisissez Aligner la sortie sur les cibles"]),
    ("Segnala un problema", ["Report a problem", "Informar de un problema", "Problem melden", "Signaler un problème"]),
    ("Segnala un problema…", ["Report a problem…", "Informar de un problema…", "Problem melden…", "Signaler un problème…"]),
    ("Sei sicuro di voler eliminare questa voce? (premi Maiusc per ignorare questo messaggio)", ["Are you sure you want to delete this entry? (hold Shift to skip this message)", "¿Seguro que quieres eliminar esta entrada? (pulsa Mayús para omitir este mensaje)", "Diesen Eintrag wirklich löschen? (Umschalt gedrückt halten, um diese Meldung zu überspringen)", "Voulez-vous vraiment supprimer cette entrée ? (maintenez Maj pour ignorer ce message)"]),
    ("Seleziona anche il tracciato da seguire.", ["Also select the path to follow.", "Selecciona también el trazado a seguir.", "Wähle auch den Pfad, dem gefolgt werden soll.", "Sélectionnez aussi le tracé à suivre."]),
    ("Seleziona anche una forma chiusa da usare come maschera.", ["Also select a closed shape to use as a mask.", "Selecciona también una forma cerrada para usar como máscara.", "Wähle auch eine geschlossene Form als Maske.", "Sélectionnez aussi une forme fermée à utiliser comme masque."]),
    ("Seleziona cerchi", ["Select circles", "Seleccionar círculos", "Kreise auswählen", "Sélectionner les cercles"]),
    ("Seleziona forme aperte", ["Select open shapes", "Seleccionar formas abiertas", "Offene Formen auswählen", "Sélectionner les formes ouvertes"]),
    ("Seleziona forme più piccole di quelle selezionate", ["Select shapes smaller than the selected ones", "Seleccionar formas más pequeñas que las seleccionadas", "Formen kleiner als die gewählten auswählen", "Sélectionner les formes plus petites que celles sélectionnées"]),
    ("Seleziona forme vettoriali da convertire.", ["Select vector shapes to convert.", "Selecciona formas vectoriales para convertir.", "Wähle Vektorformen zum Umwandeln.", "Sélectionnez des formes vectorielles à convertir."]),
    ("Seleziona le forme aperte impostate per il riempimento", ["Select open shapes set to fill", "Seleccionar las formas abiertas configuradas para relleno", "Offene Formen mit Füllung auswählen", "Sélectionner les formes ouvertes réglées en remplissage"]),
    ("Seleziona le forme contenute", ["Select contained shapes", "Seleccionar las formas contenidas", "Enthaltene Formen auswählen", "Sélectionner les formes contenues"]),
    ("Seleziona le forme da copiare e, per ultimo, il percorso.", ["Select the shapes to copy and, last, the path.", "Selecciona las formas a copiar y, por último, el trazado.", "Wähle die zu kopierenden Formen und zuletzt den Pfad.", "Sélectionnez les formes à copier puis, en dernier, le tracé."]),
    ("Seleziona le forme da tagliare e, per ultima, la forma che taglia.", ["Select the shapes to cut and, last, the cutting shape.", "Selecciona las formas a cortar y, por último, la forma que corta.", "Wähle die zu schneidenden Formen und zuletzt die schneidende Form.", "Sélectionnez les formes à découper puis, en dernier, la forme qui découpe."]),
    ("Seleziona le forme e, per ultima, una linea retta da usare come specchio.", ["Select the shapes and, last, a straight line to use as the mirror.", "Selecciona las formas y, por último, una línea recta para usar como espejo.", "Wähle die Formen und zuletzt eine gerade Linie als Spiegelachse.", "Sélectionnez les formes puis, en dernier, une ligne droite à utiliser comme miroir."]),
    ("Seleziona le forme importate", ["Select imported shapes", "Seleccionar las formas importadas", "Importierte Formen auswählen", "Sélectionner les formes importées"]),
    ("Seleziona le forme vettoriali da deformare.", ["Select the vector shapes to warp.", "Selecciona las formas vectoriales a deformar.", "Wähle die zu verzerrenden Vektorformen.", "Sélectionnez les formes vectorielles à déformer."]),
    ("Seleziona libreria", ["Select library", "Seleccionar biblioteca", "Bibliothek auswählen", "Sélectionner la bibliothèque"]),
    ("Seleziona prima un livello nella finestra Tagli / Livelli", ["First select a layer in the Cuts / Layers window", "Selecciona primero una capa en la ventana Cortes / Capas", "Wähle zuerst eine Ebene im Fenster Schnitte / Ebenen", "Sélectionnez d'abord un calque dans la fenêtre Coupes / Calques"]),
    ("Seleziona tutte le forme nel livello corrente", ["Select all shapes on current layer", "Seleccionar todas las formas de la capa actual", "Alle Formen der aktuellen Ebene auswählen", "Sélectionner toutes les formes du calque actuel"]),
    ("Seleziona un target diverso per la seconda posizione", ["Select a different target for the second position", "Selecciona un objetivo distinto para la segunda posición", "Wähle für die zweite Position ein anderes Ziel", "Sélectionnez une cible différente pour la deuxième position"]),
    ("Seleziona un testo e il tracciato da seguire.", ["Select a text and the path to follow.", "Selecciona un texto y el trazado a seguir.", "Wähle einen Text und den Pfad, dem er folgen soll.", "Sélectionnez un texte et le tracé à suivre."]),
    ("Seleziona una sola forma chiusa.", ["Select only one closed shape.", "Selecciona una sola forma cerrada.", "Wähle nur eine geschlossene Form.", "Sélectionnez une seule forme fermée."]),
    ("Seleziona una sola forma di riferimento.", ["Select only one reference shape.", "Selecciona una sola forma de referencia.", "Wähle nur eine Referenzform.", "Sélectionnez une seule forme de référence."]),
    ("Selezione deformazione (16 punti)", ["Warp selection (16 points)", "Deformar selección (16 puntos)", "Auswahl verzerren (16 Punkte)", "Déformer la sélection (16 points)"]),
    ("Selezione distorsione", ["Warp selection", "Distorsionar selección", "Auswahl verzerren", "Distordre la sélection"]),
    ("Selezione distorsione (4 punti)", ["Warp selection (4 points)", "Distorsionar selección (4 puntos)", "Auswahl verzerren (4 Punkte)", "Distordre la sélection (4 points)"]),
    ("Senza scalare", ["Without scaling", "Sin escalar", "Ohne Skalierung", "Sans mise à l'échelle"]),
    ("Separazione insufficiente tra i target", ["Insufficient separation between targets", "Separación insuficiente entre los objetivos", "Unzureichender Abstand zwischen den Zielen", "Séparation insuffisante entre les cibles"]),
    ("Sfoglia…", ["Browse…", "Examinar…", "Durchsuchen…", "Parcourir…"]),
    ("Sistema di acquisizione della fotocamera", ["Camera capture system", "Sistema de captura de la cámara", "Kamera-Aufnahmesystem", "Système de capture de la caméra"]),
    ("Solo cerchi di questa dimensione", ["Only circles of this size", "Solo círculos de este tamaño", "Nur Kreise dieser Größe", "Seulement les cercles de cette taille"]),
    ("Sorgente laser", ["Laser source", "Fuente láser", "Laserquelle", "Source laser"]),
    ("Sostituisci immagine", ["Replace image", "Reemplazar imagen", "Bild ersetzen", "Remplacer l'image"]),
    ("Sovrapposizione telecamera", ["Camera overlay", "Superposición de cámara", "Kamera-Überlagerung", "Superposition de la caméra"]),
    ("Spaziatura colonne", ["Column spacing", "Espaciado de columnas", "Spaltenabstand", "Espacement des colonnes"]),
    ("Spaziatura righe", ["Row spacing", "Espaciado de filas", "Zeilenabstand", "Espacement des lignes"]),
    ("Spaziatura tra le parti", ["Spacing between parts", "Espaciado entre piezas", "Abstand zwischen Teilen", "Espacement entre les pièces"]),
    ("Specchia attraverso la linea", ["Mirror across line", "Reflejar a través de la línea", "An Linie spiegeln", "Miroir par rapport à la ligne"]),
    ("Specchia colonne alterne", ["Mirror alternate columns", "Reflejar columnas alternas", "Jede zweite Spalte spiegeln", "Miroir des colonnes alternées"]),
    ("Specchia righe alterne", ["Mirror alternate rows", "Reflejar filas alternas", "Jede zweite Zeile spiegeln", "Miroir des lignes alternées"]),
    ("Specchiato attraverso la linea", ["Mirrored across line", "Reflejado a través de la línea", "An Linie gespiegelt", "Mis en miroir par rapport à la ligne"]),
    ("Spessore", ["Thickness", "Espesor", "Stärke", "Épaisseur"]),
    ("Sposta a centro pagina", ["Move to page center", "Mover al centro de la página", "In die Seitenmitte verschieben", "Déplacer au centre de la page"]),
    ("Sposta a destra", ["Move right", "Mover a la derecha", "Nach rechts verschieben", "Déplacer à droite"]),
    ("Sposta a sinistra", ["Move left", "Mover a la izquierda", "Nach links verschieben", "Déplacer à gauche"]),
    ("Sposta colonne alterne", ["Shift alternate columns", "Desplazar columnas alternas", "Jede zweite Spalte versetzen", "Décaler les colonnes alternées"]),
    ("Sposta il laser a destra", ["Move laser right", "Mover el láser a la derecha", "Laser nach rechts fahren", "Déplacer le laser à droite"]),
    ("Sposta il laser a sinistra", ["Move laser left", "Mover el láser a la izquierda", "Laser nach links fahren", "Déplacer le laser à gauche"]),
    ("Sposta il laser verso il basso", ["Move laser down", "Mover el láser hacia abajo", "Laser nach unten fahren", "Déplacer le laser vers le bas"]),
    ("Sposta in alto a destra", ["Move to top right", "Mover arriba a la derecha", "Nach oben rechts verschieben", "Déplacer en haut à droite"]),
    ("Sposta in alto a sinistra", ["Move to top left", "Mover arriba a la izquierda", "Nach oben links verschieben", "Déplacer en haut à gauche"]),
    ("Sposta in basso", ["Move down", "Mover abajo", "Nach unten verschieben", "Déplacer en bas"]),
    ("Sposta in basso a destra", ["Move to bottom right", "Mover abajo a la derecha", "Nach unten rechts verschieben", "Déplacer en bas à droite"]),
    ("Sposta in basso a sinistra", ["Move to bottom left", "Mover abajo a la izquierda", "Nach unten links verschieben", "Déplacer en bas à gauche"]),
    ("Sposta laser nella selezione", ["Move laser to selection", "Mover el láser a la selección", "Laser zur Auswahl fahren", "Déplacer le laser vers la sélection"]),
    ("Sposta oggetti selezionati", ["Move selected objects", "Mover objetos seleccionados", "Gewählte Objekte verschieben", "Déplacer les objets sélectionnés"]),
    ("Sposta righe alterne", ["Shift alternate rows", "Desplazar filas alternas", "Jede zweite Zeile versetzen", "Décaler les lignes alternées"]),
    ("Sposta sopra", ["Move up", "Mover arriba", "Nach oben verschieben", "Déplacer en haut"]),
    ("Spostamento linea", ["Line shift", "Desplazamiento de línea", "Zeilenverschiebung", "Décalage de ligne"]),
    ("Spunta ogni voce per avviare", ["Tick every item to start", "Marca cada elemento para iniciar", "Jeden Punkt abhaken, um zu starten", "Cochez chaque élément pour démarrer"]),
    ("Stampa (mantieni i colori)", ["Print (keep colours)", "Imprimir (mantener colores)", "Drucken (Farben beibehalten)", "Imprimer (garder les couleurs)"]),
    ("Stampa (solo nero)", ["Print (black only)", "Imprimir (solo negro)", "Drucken (nur Schwarz)", "Imprimer (noir uniquement)"]),
    ("Stampa e taglia", ["Print and cut", "Imprimir y cortar", "Drucken und Schneiden", "Imprimer et découper"]),
    ("Stampa e taglia reimpostato", ["Print and cut reset", "Imprimir y cortar restablecido", "Drucken und Schneiden zurückgesetzt", "Imprimer et découper réinitialisé"]),
    ("Stampa e taglia: {}", ["Print and cut: {}", "Imprimir y cortar: {}", "Drucken und Schneiden: {}", "Imprimer et découper : {}"]),
    ("Stampa non riuscita: {}", ["Printing failed: {}", "Impresión fallida: {}", "Drucken fehlgeschlagen: {}", "Échec de l'impression : {}"]),
    ("Stato attuale · {} forme", ["Current state · {} shapes", "Estado actual · {} formas", "Aktueller Zustand · {} Formen", "État actuel · {} formes"]),
    ("Stato predefinito \"Taglia selezionato\"", ["Default \"Cut selected\" state", "Estado predeterminado \"Cortar seleccionado\"", "Standardzustand \"Auswahl schneiden\"", "État par défaut \"Couper la sélection\""]),
    ("Stato predefinito \"Usa origine selezione\"", ["Default \"Use selection origin\" state", "Estado predeterminado \"Usar origen de selección\"", "Standardzustand \"Auswahlursprung verwenden\"", "État par défaut \"Utiliser l'origine de la sélection\""]),
    ("Stimato: {}", ["Estimated: {}", "Estimado: {}", "Geschätzt: {}", "Estimé : {}"]),
    ("Strumenti Web", ["Web Tools", "Herramientas web", "Web-Werkzeuge", "Outils Web"]),
    ("Strumento", ["Tool", "Herramienta", "Werkzeug", "Outil"]),
    ("Successivo ▶", ["Next ▶", "Siguiente ▶", "Weiter ▶", "Suivant ▶"]),
    ("Suffisso user agent:", ["User agent suffix:", "Sufijo de agente de usuario:", "User-Agent-Suffix:", "Suffixe de l'agent utilisateur :"]),
    ("Svuota", ["Clear", "Vaciar", "Leeren", "Vider"]),
    ("Svuota cronologia", ["Clear history", "Vaciar historial", "Verlauf leeren", "Effacer l'historique"]),
    ("Svuota elenco", ["Clear list", "Vaciar lista", "Liste leeren", "Vider la liste"]),
    ("Taglia / Copia / Incolla", ["Cut / Copy / Paste", "Cortar / Copiar / Pegar", "Ausschneiden / Kopieren / Einfügen", "Couper / Copier / Coller"]),
    ("Tasti di scelta rapida", ["Keyboard shortcuts", "Atajos de teclado", "Tastenkürzel", "Raccourcis clavier"]),
    ("Telecamere trovate su questo computer", ["Cameras found on this computer", "Cámaras encontradas en este equipo", "Auf diesem Computer gefundene Kameras", "Caméras trouvées sur cet ordinateur"]),
    ("Telefono", ["Phone", "Teléfono", "Telefon", "Téléphone"]),
    ("Tema di sistema", ["System theme", "Tema del sistema", "Systemdesign", "Thème du système"]),
    ("Test del materiale", ["Material test", "Prueba de material", "Materialtest", "Test de matériau"]),
    ("Testo applicato al tracciato", ["Text applied to path", "Texto aplicado al trazado", "Text auf Pfad angewendet", "Texte appliqué au tracé"]),
    ("Testo valutato", ["Evaluated text", "Texto evaluado", "Ausgewerteter Text", "Texte évalué"]),
    ("Testo variabile", ["Variable text", "Texto variable", "Variabler Text", "Texte variable"]),
    ("Testo variabile: numeri di serie (d, h, H; es. SN-0dddd), data e ora (es. yyyy-MM-dd hh:mm) o unione CSV (%0, %1… = colonne della riga attuale). Il contatore si imposta nella scheda Testo variabile.", ["Variable text: serial numbers (d, h, H; e.g. SN-0dddd), date and time (e.g. yyyy-MM-dd hh:mm) or CSV merge (%0, %1… = columns of the current row). The counter is set in the Variable text tab.", "Texto variable: números de serie (d, h, H; p. ej. SN-0dddd), fecha y hora (p. ej. yyyy-MM-dd hh:mm) o combinación CSV (%0, %1… = columnas de la fila actual). El contador se ajusta en la pestaña Texto variable.", "Variabler Text: Seriennummern (d, h, H; z. B. SN-0dddd), Datum und Uhrzeit (z. B. yyyy-MM-dd hh:mm) oder CSV-Zusammenführung (%0, %1… = Spalten der aktuellen Zeile). Der Zähler wird im Reiter Variabler Text eingestellt.", "Texte variable : numéros de série (d, h, H ; ex. SN-0dddd), date et heure (ex. yyyy-MM-dd hh:mm) ou fusion CSV (%0, %1… = colonnes de la ligne actuelle). Le compteur se règle dans l'onglet Texte variable."]),
    ("Tieni premuto Cmd/Ctrl per non unire i pezzi, Maiusc per spostare il tratto sul livello selezionato", ["Hold Cmd/Ctrl to keep pieces apart, Shift to move the stroke to the selected layer", "Mantén Cmd/Ctrl para no unir las piezas, Mayús para mover el trazo a la capa seleccionada", "Cmd/Strg halten, um Teile nicht zu verbinden, Umschalt, um den Strich auf die gewählte Ebene zu verschieben", "Maintenez Cmd/Ctrl pour ne pas joindre les morceaux, Maj pour déplacer le trait sur le calque sélectionné"]),
    ("Tipo di codice a barre", ["Barcode type", "Tipo de código de barras", "Barcode-Typ", "Type de code-barres"]),
    ("Tipo rotazione", ["Rotary type", "Tipo de rotativo", "Drehachsentyp", "Type de rotatif"]),
    ("Tolleranza", ["Tolerance", "Tolerancia", "Toleranz", "Tolérance"]),
    ("Tolleranza curva (mm)", ["Curve tolerance (mm)", "Tolerancia de curva (mm)", "Kurventoleranz (mm)", "Tolérance de courbe (mm)"]),
    ("Tolleranza selezione clic (pixel)", ["Click selection tolerance (pixels)", "Tolerancia de selección por clic (píxeles)", "Klick-Auswahltoleranz (Pixel)", "Tolérance de sélection au clic (pixels)"]),
    ("Traccia immagine", ["Trace image", "Vectorizar imagen", "Bild nachzeichnen", "Vectoriser l'image"]),
    ("Traccia immagine multi-file  (Labs)", ["Multi-file trace image  (Labs)", "Vectorizar imagen multiarchivo  (Labs)", "Mehrere Bilder nachzeichnen  (Labs)", "Vectoriser plusieurs images  (Labs)"]),
    ("Tracciati chiusi: {}", ["Paths closed: {}", "Trazados cerrados: {}", "Pfade geschlossen: {}", "Tracés fermés : {}"]),
    ("Trascina i punti per deformare la selezione · Invio applica · Esc annulla", ["Drag the points to warp the selection · Enter applies · Esc cancels", "Arrastra los puntos para deformar la selección · Intro aplica · Esc cancela", "Punkte ziehen, um die Auswahl zu verzerren · Eingabe übernimmt · Esc bricht ab", "Faites glisser les points pour déformer la sélection · Entrée applique · Échap annule"]),
    ("Trascorso: {}", ["Elapsed: {}", "Transcurrido: {}", "Vergangen: {}", "Écoulé : {}"]),
    ("Trovate {} forme duplicate: vuoi eliminarle?", ["Found {} duplicate shapes: delete them?", "Se encontraron {} formas duplicadas: ¿eliminarlas?", "{} doppelte Formen gefunden: löschen?", "{} formes en double trouvées : les supprimer ?"]),
    ("URL", ["URL", "URL", "URL", "URL"]),
    ("URL:", ["URL:", "URL:", "URL:", "URL :"]),
    ("Un dominio per riga", ["One domain per line", "Un dominio por línea", "Eine Domain pro Zeile", "Un domaine par ligne"]),
    ("Una voce per riga:", ["One item per line:", "Un elemento por línea:", "Ein Eintrag pro Zeile:", "Un élément par ligne :"]),
    ("Unione", ["Union", "Unión", "Vereinigung", "Union"]),
    ("Unione booleana", ["Boolean union", "Unión booleana", "Boolesche Vereinigung", "Union booléenne"]),
    ("Unisci automaticamente le forme selezionate", ["Auto-join selected shapes", "Unir automáticamente las formas seleccionadas", "Gewählte Formen automatisch verbinden", "Joindre automatiquement les formes sélectionnées"]),
    ("Unisci estremità entro", ["Join ends within", "Unir extremos dentro de", "Enden verbinden innerhalb", "Joindre les extrémités à moins de"]),
    ("Unisci libreria con", ["Merge library with", "Combinar biblioteca con", "Bibliothek zusammenführen mit", "Fusionner la bibliothèque avec"]),
    ("Unite {} voci nuove", ["Merged {} new entries", "Combinadas {} entradas nuevas", "{} neue Einträge zusammengeführt", "{} nouvelles entrées fusionnées"]),
    ("Unità di controllo", ["Control units", "Unidades de control", "Steuereinheiten", "Unités de contrôle"]),
    ("Unità di progettazione", ["Design units", "Unidades de diseño", "Designeinheiten", "Unités de conception"]),
    ("Usa M7 invece di M8", ["Use M7 instead of M8", "Usar M7 en lugar de M8", "M7 statt M8 verwenden", "Utiliser M7 au lieu de M8"]),
    ("Usa appunti di sistema", ["Use system clipboard", "Usar el portapapeles del sistema", "System-Zwischenablage verwenden", "Utiliser le presse-papiers du système"]),
    ("Usa origine selezione", ["Use selection origin", "Usar origen de selección", "Auswahlursprung verwenden", "Utiliser l'origine de la sélection"]),
    ("Usa sfondo scuro", ["Use dark background", "Usar fondo oscuro", "Dunklen Hintergrund verwenden", "Utiliser un fond sombre"]),
    ("Utilizza le finestre di dialogo interne Carica / Salva", ["Use the built-in Load / Save dialogs", "Usar los diálogos internos Cargar / Guardar", "Integrierte Dialoge Laden / Speichern verwenden", "Utiliser les fenêtres internes Charger / Enregistrer"]),
    ("Valutazione del testo", ["Text evaluation", "Evaluación del texto", "Textauswertung", "Évaluation du texte"]),
    ("Vel./Pot. (mm/s / %)", ["Speed/Pwr (mm/s / %)", "Vel./Pot. (mm/s / %)", "Geschw./Leist. (mm/s / %)", "Vit./Puiss. (mm/s / %)"]),
    ("Veloce", ["Fast", "Rápido", "Schnell", "Rapide"]),
    ("Velocità (mm/s)", ["Speed (mm/s)", "Velocidad (mm/s)", "Geschwindigkeit (mm/s)", "Vitesse (mm/s)"]),
    ("Velocità massima X:", ["Max speed X:", "Velocidad máxima X:", "Maximale Geschwindigkeit X:", "Vitesse maximale X :"]),
    ("Velocità rapida:", ["Rapid speed:", "Velocidad rápida:", "Eilganggeschwindigkeit:", "Vitesse rapide :"]),
    ("Visualizza documentazione API", ["View API documentation", "Ver documentación de la API", "API-Dokumentation anzeigen", "Voir la documentation de l'API"]),
    ("Visualizza spaziatura griglia", ["Display grid spacing", "Mostrar espaciado de la cuadrícula", "Rasterabstand anzeigen", "Afficher l'espacement de la grille"]),
    ("Voce aggiornata dal livello {}", ["Entry updated from layer {}", "Entrada actualizada desde la capa {}", "Eintrag aus Ebene {} aktualisiert", "Entrée mise à jour depuis le calque {}"]),
    ("WI-FI", ["WI-FI", "WI-FI", "WLAN", "WI-FI"]),
    ("Y Asse", ["Y Axis", "Eje Y", "Y-Achse", "Axe Y"]),
    ("Z Asse", ["Z Axis", "Eje Z", "Z-Achse", "Axe Z"]),
    ("mm per rotazione", ["mm per rotation", "mm por rotación", "mm pro Umdrehung", "mm par rotation"]),
    ("non è una libreria di LightBurn", ["is not a LightBurn library", "no es una biblioteca de LightBurn", "ist keine LightBurn-Bibliothek", "n'est pas une bibliothèque LightBurn"]),
    ("pkexec non è installato: serve per chiedere la password", ["pkexec is not installed: it is needed to ask for the password", "pkexec no está instalado: hace falta para pedir la contraseña", "pkexec ist nicht installiert: es wird für die Passwortabfrage benötigt", "pkexec n'est pas installé : il est nécessaire pour demander le mot de passe"]),
    ("{} (copia)", ["{} (copy)", "{} (copia)", "{} (Kopie)", "{} (copie)"]),
    ("{}: tracciati aperti da {} a {}", ["{}: open paths from {} to {}", "{}: trazados abiertos de {} a {}", "{}: offene Pfade von {} auf {}", "{} : tracés ouverts de {} à {}"]),
    ("{}: {} righe", ["{}: {} rows", "{}: {} filas", "{}: {} Zeilen", "{} : {} lignes"]),
    ("◀ Precedente", ["◀ Previous", "◀ Anterior", "◀ Zurück", "◀ Précédent"]),
    ("4. Allinea l'output: il lavoro verrà ruotato e spostato sui target stampati.", ["4. Align the output: the job will be rotated and moved onto the printed targets.", "4. Alinea la salida: el trabajo se girará y moverá sobre los objetivos impresos.", "4. Ausgabe ausrichten: der Auftrag wird gedreht und auf die gedruckten Ziele verschoben.", "4. Alignez la sortie : le travail sera pivoté et déplacé sur les cibles imprimées."]),
    ("Allinea l'output agli obiettivi (senza scalare)", ["Align output to targets (no scaling)", "Alinear la salida a los objetivos (sin escalar)", "Ausgabe an Zielen ausrichten (ohne Skalierung)", "Aligner la sortie sur les cibles (sans mise à l'échelle)"]),
    ("Applica maschera all'immagine", ["Apply mask to image", "Aplicar máscara a la imagen", "Maske auf Bild anwenden", "Appliquer un masque à l'image"]),
    ("Consenti l'accesso API dalla rete", ["Allow API access from the network", "Permitir el acceso API desde la red", "API-Zugriff aus dem Netzwerk erlauben", "Autoriser l'accès API depuis le réseau"]),
    ("Consenti l'accesso al laser", ["Allow laser access", "Permitir el acceso al láser", "Laserzugriff erlauben", "Autoriser l'accès au laser"]),
    ("Consenti l'importazione sui livelli degli strumenti", ["Allow importing onto tool layers", "Permitir importar en las capas de herramientas", "Import auf Werkzeugebenen erlauben", "Autoriser l'import sur les calques d'outils"]),
    ("Continuando, riconosci che (a) questa funzione è regolata dai termini e dall'informativa sulla privacy della terza parte; e (b) RayEtch non è responsabile di perdite, danni, violazioni di dati, interruzioni o altri problemi derivanti dall'uso del sito o dei servizi di terze parti.", ["By continuing, you acknowledge that (a) this feature is governed by the third party's terms and privacy policy; and (b) RayEtch is not responsible for any loss, damage, data breach, interruption or other issue arising from your use of the third-party website or services.", "Al continuar, reconoces que (a) esta función se rige por los términos y la política de privacidad del tercero; y (b) RayEtch no es responsable de pérdidas, daños, filtraciones de datos, interrupciones u otros problemas derivados del uso del sitio o de los servicios de terceros.", "Indem du fortfährst, erkennst du an, dass (a) diese Funktion den Bedingungen und Datenschutzrichtlinien des Drittanbieters unterliegt und (b) RayEtch nicht für Verluste, Schäden, Datenlecks, Unterbrechungen oder andere Probleme haftet, die aus der Nutzung der Website oder Dienste Dritter entstehen.", "En continuant, vous reconnaissez que (a) cette fonction est régie par les conditions et la politique de confidentialité du tiers ; et (b) RayEtch n'est pas responsable des pertes, dommages, violations de données, interruptions ou autres problèmes découlant de l'utilisation du site ou des services tiers."]),
    ("Diametri dell'oggetto ai bordi sinistro e destro della selezione: il disegno viene stretto dove l'oggetto è più sottile.", ["Object diameters at the left and right edges of the selection: the design is narrowed where the object is thinner.", "Diámetros del objeto en los bordes izquierdo y derecho de la selección: el diseño se estrecha donde el objeto es más fino.", "Objektdurchmesser am linken und rechten Rand der Auswahl: das Design wird dort gestaucht, wo das Objekt dünner ist.", "Diamètres de l'objet aux bords gauche et droit de la sélection : le dessin est resserré là où l'objet est plus fin."]),
    ("Disegno a DPI elevato dell'area di lavoro (più lento e dettaglio più preciso)", ["High-DPI drawing of the work area (slower, finer detail)", "Dibujo en alta resolución del área de trabajo (más lento y con más detalle)", "Arbeitsbereich in hoher Auflösung zeichnen (langsamer, feinere Details)", "Dessin haute résolution de la zone de travail (plus lent, détails plus fins)"]),
    ("Esegui controlli delle dimensioni dello schermo all'avvio", ["Check the screen size at startup", "Comprobar el tamaño de la pantalla al iniciar", "Bildschirmgröße beim Start prüfen", "Vérifier la taille de l'écran au démarrage"]),
    ("File CSV per l'unione", ["CSV file for merging", "Archivo CSV para la combinación", "CSV-Datei für die Zusammenführung", "Fichier CSV pour la fusion"]),
    ("Forma non compatibile: seleziona un percorso chiuso semplice (non un gruppo, un'immagine o una forma composta).", ["Shape not supported: select a simple closed path (not a group, an image or a compound shape).", "Forma no compatible: selecciona un trazado cerrado simple (no un grupo, una imagen o una forma compuesta).", "Form nicht unterstützt: wähle einen einfachen geschlossenen Pfad (keine Gruppe, kein Bild, keine zusammengesetzte Form).", "Forme non compatible : sélectionnez un tracé fermé simple (pas un groupe, une image ou une forme composée)."]),
    ("Il file RLD (progetto Ruida) è stato letto, ma non contiene forme importabili: come nel programma originale, se ne legge solo l'intestazione. Esporta il disegno come .rd per importarlo.", ["The RLD file (Ruida project) was read but has no importable shapes: as in the original program, only its header is read. Export the design as .rd to import it.", "Se leyó el archivo RLD (proyecto Ruida), pero no contiene formas importables: como en el programa original, solo se lee su encabezado. Exporta el diseño como .rd para importarlo.", "Die RLD-Datei (Ruida-Projekt) wurde gelesen, enthält aber keine importierbaren Formen: wie im Originalprogramm wird nur der Kopf gelesen. Exportiere das Design als .rd, um es zu importieren.", "Le fichier RLD (projet Ruida) a été lu, mais il ne contient aucune forme importable : comme dans le programme d'origine, seul son en-tête est lu. Exportez le dessin en .rd pour l'importer."]),
    ("Il modello 3D visto dall'alto è vuoto.", ["The 3D model seen from above is empty.", "El modelo 3D visto desde arriba está vacío.", "Das 3D-Modell ist von oben gesehen leer.", "Le modèle 3D vu de dessus est vide."]),
    ("In arrivo: questa funzione sarà aggiunta in un secondo momento. Per ora l'impostazione viene solo ricordata.", ["Coming soon: this feature will be added later. For now the setting is only remembered.", "Próximamente: esta función se añadirá más adelante. Por ahora el ajuste solo se recuerda.", "Demnächst: diese Funktion kommt später. Vorerst wird die Einstellung nur gespeichert.", "Bientôt : cette fonction sera ajoutée plus tard. Pour l'instant, le réglage est seulement mémorisé."]),
    ("Incorporamento: {} di {} oggetti nell'area di lavoro (gli altri non entrano).", ["Nesting: {} of {} objects in the work area (the others don't fit).", "Anidado: {} de {} objetos en el área de trabajo (los demás no caben).", "Verschachtelung: {} von {} Objekten im Arbeitsbereich (die übrigen passen nicht).", "Imbrication : {} sur {} objets dans la zone de travail (les autres ne tiennent pas)."]),
    ("L'uso di questi servizi può essere soggetto a termini e informative sulla privacy separati, che sei tenuto a leggere e rispettare.", ["Using these services may be subject to separate terms and privacy policies, which you are responsible for reading and following.", "El uso de estos servicios puede estar sujeto a términos y políticas de privacidad independientes, que debes leer y cumplir.", "Die Nutzung dieser Dienste kann eigenen Bedingungen und Datenschutzrichtlinien unterliegen, die du lesen und einhalten musst.", "L'utilisation de ces services peut être soumise à des conditions et politiques de confidentialité distinctes, que vous devez lire et respecter."]),
    ("La forma non copre l'immagine.", ["The shape doesn't cover the image.", "La forma no cubre la imagen.", "Die Form überdeckt das Bild nicht.", "La forme ne couvre pas l'image."]),
    ("Le impostazioni del test materiale si salvano con l'icona Salva della finestra del test", ["Material test settings are saved with the Save icon in the test window", "Los ajustes de la prueba de material se guardan con el icono Guardar de la ventana de la prueba", "Materialtest-Einstellungen werden mit dem Speichern-Symbol im Testfenster gespeichert", "Les réglages du test de matériau s'enregistrent avec l'icône Enregistrer de la fenêtre du test"]),
    ("Le parti si incastrano secondo la loro forma reale, dalla più grande, in alto a sinistra dell'area di lavoro. I fori interni restano vuoti.", ["Parts fit together by their real shape, largest first, from the top left of the work area. Inner holes stay empty.", "Las piezas encajan según su forma real, de la más grande, arriba a la izquierda del área de trabajo. Los agujeros interiores quedan vacíos.", "Teile werden nach ihrer echten Form verschachtelt, das größte zuerst, oben links im Arbeitsbereich. Innere Löcher bleiben leer.", "Les pièces s'emboîtent selon leur forme réelle, de la plus grande, en haut à gauche de la zone de travail. Les trous intérieurs restent vides."]),
    ("Le preimpostazioni di 'Nessuno spessore' non hanno uno spessore specifico e sono generalmente utilizzate per la marcatura di superfici, scansioni e così via", ["'No thickness' presets have no specific thickness and are generally used for surface marking, scanning and so on", "Los preajustes de 'Sin espesor' no tienen un espesor específico y se suelen usar para marcar superficies, escanear, etc.", "Vorgaben mit 'Keine Stärke' haben keine bestimmte Stärke und dienen meist zum Oberflächenmarkieren, Scannen usw.", "Les préréglages 'Aucune épaisseur' n'ont pas d'épaisseur précise et servent généralement au marquage de surface, au balayage, etc."]),
    ("Mostra la croce al centro dell'area di lavoro", ["Show the cross at the center of the work area", "Mostrar la cruz en el centro del área de trabajo", "Kreuz in der Mitte des Arbeitsbereichs anzeigen", "Afficher la croix au centre de la zone de travail"]),
    ("Mostra le note all'apertura del file", ["Show notes when opening the file", "Mostrar las notas al abrir el archivo", "Notizen beim Öffnen der Datei anzeigen", "Afficher les notes à l'ouverture du fichier"]),
    ("Nell'archivio manca il modello 3D.", ["The 3D model is missing from the archive.", "Falta el modelo 3D en el archivo.", "Im Archiv fehlt das 3D-Modell.", "Le modèle 3D manque dans l'archive."]),
    ("Password non inserita: l'accesso non è stato concesso", ["Password not entered: access was not granted", "Contraseña no introducida: no se concedió el acceso", "Passwort nicht eingegeben: kein Zugriff erteilt", "Mot de passe non saisi : l'accès n'a pas été accordé"]),
    ("Per ora i tasti non si possono cambiare: questo è l'elenco di quelli attivi.", ["Keys can't be changed for now: this is the list of the active ones.", "Por ahora las teclas no se pueden cambiar: esta es la lista de las activas.", "Die Tasten lassen sich vorerst nicht ändern: dies ist die Liste der aktiven.", "Les touches ne peuvent pas encore être modifiées : voici la liste de celles actives."]),
    ("Per un'unità a rulli i valori qui sotto non sono necessari.", ["For a roller rotary the values below are not required.", "Para un rotativo de rodillos los valores de abajo no son necesarios.", "Für eine Rollen-Drehachse sind die Werte unten nicht erforderlich.", "Pour un rotatif à rouleaux, les valeurs ci-dessous ne sont pas nécessaires."]),
    ("Porta avanti nell'ordine di disegno", ["Bring forward in drawing order", "Adelantar en el orden de dibujo", "In der Zeichenreihenfolge nach vorne", "Avancer dans l'ordre de dessin"]),
    ("Porta indietro nell'ordine di disegno", ["Send backward in drawing order", "Retrasar en el orden de dibujo", "In der Zeichenreihenfolge nach hinten", "Reculer dans l'ordre de dessin"]),
    ("RayEtch non ha ancora un'interfaccia API: questa impostazione viene solo ricordata.", ["RayEtch has no API interface yet: this setting is only remembered.", "RayEtch aún no tiene una interfaz API: este ajuste solo se recuerda.", "RayEtch hat noch keine API-Schnittstelle: diese Einstellung wird nur gespeichert.", "RayEtch n'a pas encore d'interface API : ce réglage est seulement mémorisé."]),
    ("RayEtch non ha il permesso di usare {}: premi «Consenti l'accesso al laser».", ["RayEtch is not allowed to use {}: press «Allow laser access».", "RayEtch no tiene permiso para usar {}: pulsa «Permitir el acceso al láser».", "RayEtch darf {} nicht verwenden: drücke «Laserzugriff erlauben».", "RayEtch n'a pas l'autorisation d'utiliser {} : appuyez sur «Autoriser l'accès au laser»."]),
    ("Riproduci il suono dell'errore se l'invio del file fallisce", ["Play the error sound if sending the file fails", "Reproducir el sonido de error si falla el envío del archivo", "Fehlerton abspielen, wenn das Senden der Datei fehlschlägt", "Jouer le son d'erreur si l'envoi du fichier échoue"]),
    ("Ritaglia le sezioni di tracciati facendo clic (⌘K)\nTieni premuto ⌘ mentre fai clic per impedire l'unione automatica del risultato\nTieni premuto Maiusc per spostare il tratto sul livello selezionato", ["Trim path sections by clicking (⌘K)\nHold ⌘ while clicking to stop the result from being auto-joined\nHold Shift to move the stroke to the selected layer", "Recorta secciones de trazados haciendo clic (⌘K)\nMantén ⌘ al hacer clic para evitar la unión automática del resultado\nMantén Mayús para mover el trazo a la capa seleccionada", "Pfadabschnitte per Klick trimmen (⌘K)\n⌘ beim Klicken halten, um das automatische Verbinden zu verhindern\nUmschalt halten, um den Strich auf die gewählte Ebene zu verschieben", "Rognez des sections de tracés en cliquant (⌘K)\nMaintenez ⌘ en cliquant pour empêcher la jonction automatique du résultat\nMaintenez Maj pour déplacer le trait sur le calque sélectionné"]),
    ("Salva/carica le impostazioni dell'unità rotante con i file di progetto", ["Save/load rotary settings with project files", "Guardar/cargar los ajustes del rotativo con los archivos de proyecto", "Drehachseneinstellungen mit Projektdateien speichern/laden", "Enregistrer/charger les réglages du rotatif avec les fichiers de projet"]),
    ("Scarica la libreria dei materiali corrente dall'elenco delle opzioni. Il file della libreria non sarà eliminato.", ["Unload the current material library from the list. The library file will not be deleted.", "Descarga la biblioteca de materiales actual de la lista. El archivo de la biblioteca no se eliminará.", "Entfernt die aktuelle Materialbibliothek aus der Liste. Die Bibliotheksdatei wird nicht gelöscht.", "Retire la bibliothèque de matériaux actuelle de la liste. Le fichier de la bibliothèque ne sera pas supprimé."]),
    ("Scegli una frequenza di fotogrammi preferita della telecamera per controllare l'esposizione", ["Choose a preferred camera frame rate to control exposure", "Elige una frecuencia de fotogramas de cámara preferida para controlar la exposición", "Bevorzugte Kamera-Bildrate wählen, um die Belichtung zu steuern", "Choisissez une fréquence d'images de caméra préférée pour contrôler l'exposition"]),
    ("Se i mm per rotazione sono giusti, l'oggetto fa un giro completo di 360°, si ferma, poi torna al punto di partenza.", ["If the mm per rotation are right, the object turns a full 360°, pauses, then returns to the starting point.", "Si los mm por rotación son correctos, el objeto da una vuelta completa de 360°, se detiene y vuelve al punto de partida.", "Stimmen die mm pro Umdrehung, dreht sich das Objekt einmal um 360°, hält an und kehrt zum Ausgangspunkt zurück.", "Si les mm par rotation sont justes, l'objet fait un tour complet de 360°, s'arrête, puis revient au point de départ."]),
    ("Seleziona l'immagine (non ruotata) e una forma chiusa con cui ritagliarla.", ["Select the image (not rotated) and a closed shape to crop it with.", "Selecciona la imagen (sin girar) y una forma cerrada con la que recortarla.", "Wähle das Bild (nicht gedreht) und eine geschlossene Form zum Zuschneiden.", "Sélectionnez l'image (non pivotée) et une forme fermée pour la recadrer."]),
    ("Seleziona un'immagine da tracciare.", ["Select an image to trace.", "Selecciona una imagen para vectorizar.", "Wähle ein Bild zum Nachzeichnen.", "Sélectionnez une image à vectoriser."]),
    ("Seleziona un'immagine e le forme chiuse da usare come maschera.", ["Select an image and the closed shapes to use as a mask.", "Selecciona una imagen y las formas cerradas para usar como máscara.", "Wähle ein Bild und die geschlossenen Formen als Maske.", "Sélectionnez une image et les formes fermées à utiliser comme masque."]),
    ("Seleziona un'immagine.", ["Select an image.", "Selecciona una imagen.", "Wähle ein Bild.", "Sélectionnez une image."]),
    ("Serie: d = cifra, h/H = esadecimale, 0 = riempi con zeri (es. SN-0dddd). Data/Ora: yyyy MM dd hh mm ss, 'testo' tra apici. CSV: %0, %1… colonne della riga Attuale.", ["Serial: d = digit, h/H = hexadecimal, 0 = pad with zeros (e.g. SN-0dddd). Date/Time: yyyy MM dd hh mm ss, 'text' in quotes. CSV: %0, %1… columns of the Current row.", "Serie: d = dígito, h/H = hexadecimal, 0 = rellenar con ceros (p. ej. SN-0dddd). Fecha/Hora: yyyy MM dd hh mm ss, 'texto' entre comillas. CSV: %0, %1… columnas de la fila Actual.", "Serie: d = Ziffer, h/H = hexadezimal, 0 = mit Nullen auffüllen (z. B. SN-0dddd). Datum/Uhrzeit: yyyy MM dd hh mm ss, 'Text' in Anführungszeichen. CSV: %0, %1… Spalten der Zeile Aktuell.", "Série : d = chiffre, h/H = hexadécimal, 0 = compléter par des zéros (ex. SN-0dddd). Date/Heure : yyyy MM dd hh mm ss, 'texte' entre apostrophes. CSV : %0, %1… colonnes de la ligne Actuelle."]),
    ("Sposta il laser verso l'alto", ["Move laser up", "Mover el láser hacia arriba", "Laser nach oben fahren", "Déplacer le laser vers le haut"]),
    ("Tema dell'applicazione", ["Application theme", "Tema de la aplicación", "Anwendungsdesign", "Thème de l'application"]),
    ("Uscita specchio verso l'unità rotante", ["Mirror output to rotary", "Salida en espejo hacia el rotativo", "Ausgabe zur Drehachse spiegeln", "Sortie en miroir vers le rotatif"]),
    ("Velocità d'angolo minima:", ["Minimum corner speed:", "Velocidad mínima en esquinas:", "Minimale Eckengeschwindigkeit:", "Vitesse minimale dans les angles :"]),
    // names kept in lists (settings tabs, slider levels, units, laser sources, bar code options)
    ("Alta", ["High", "Alta", "Hoch", "Haute"]),
    ("Altre impostazioni", ["Other settings", "Otros ajustes", "Weitere Einstellungen", "Autres réglages"]),
    ("Bassa", ["Low", "Baja", "Niedrig", "Basse"]),
    ("Blu + Fibra", ["Blue + Fiber", "Azul + Fibra", "Blau + Faser", "Bleu + Fibre"]),
    ("Blu + IR", ["Blue + IR", "Azul + IR", "Blau + IR", "Bleu + IR"]),
    ("Blu + MOPA", ["Blue + MOPA", "Azul + MOPA", "Blau + MOPA", "Bleu + MOPA"]),
    ("Centimetri", ["Centimeters", "Centímetros", "Zentimeter", "Centimètres"]),
    ("Data/Ora", ["Date/Time", "Fecha/Hora", "Datum/Uhrzeit", "Date/Heure"]),
    ("Dati", ["Data", "Datos", "Daten", "Données"]),
    ("Default", ["Default", "Predeterminado", "Standard", "Par défaut"]),
    ("Dimensioni / Unità", ["Dimensions / Units", "Dimensiones / Unidades", "Abmessungen / Einheiten", "Dimensions / Unités"]),
    ("Diodo blu", ["Blue diode", "Diodo azul", "Blaue Diode", "Diode bleue"]),
    ("Enorme", ["Huge", "Enorme", "Riesig", "Énorme"]),
    ("Estensioni", ["Extensions", "Extensiones", "Erweiterungen", "Extensions"]),
    ("Fotocamera", ["Camera", "Cámara", "Kamera", "Caméra"]),
    ("GS1", ["GS1", "GS1", "GS1", "GS1"]),
    ("Grande", ["Large", "Grande", "Groß", "Grande"]),
    ("Importa/Esporta", ["Import/Export", "Importar/Exportar", "Import/Export", "Importer/Exporter"]),
    ("Impostazioni di base", ["Basic settings", "Ajustes básicos", "Grundeinstellungen", "Réglages de base"]),
    ("Laser CO2", ["CO2 laser", "Láser CO2", "CO2-Laser", "Laser CO2"]),
    ("Laser CO2 + IR", ["CO2 + IR laser", "Láser CO2 + IR", "CO2- + IR-Laser", "Laser CO2 + IR"]),
    ("Laser MOPA", ["MOPA laser", "Láser MOPA", "MOPA-Laser", "Laser MOPA"]),
    ("Laser UV", ["UV laser", "Láser UV", "UV-Laser", "Laser UV"]),
    ("Laser a diodo", ["Diode laser", "Láser de diodo", "Diodenlaser", "Laser à diode"]),
    ("Massima", ["Maximum", "Máxima", "Maximal", "Maximale"]),
    ("Media", ["Medium", "Media", "Mittel", "Moyenne"]),
    ("Metri", ["Meters", "Metros", "Meter", "Mètres"]),
    ("Micron", ["Microns", "Micras", "Mikrometer", "Microns"]),
    ("Molto grande", ["Very large", "Muy grande", "Sehr groß", "Très grande"]),
    ("Normale", ["Normal", "Normal", "Normal", "Normale"]),
    ("Numero di serie", ["Serial number", "Número de serie", "Seriennummer", "Numéro de série"]),
    ("Piccola", ["Small", "Pequeña", "Klein", "Petite"]),
    ("Piedi", ["Feet", "Pies", "Fuß", "Pieds"]),
    ("Più grande", ["Larger", "Más grande", "Größer", "Plus grande"]),
    ("Schermo", ["Display", "Pantalla", "Anzeige", "Affichage"]),
    ("Sconosciuto", ["Unknown", "Desconocido", "Unbekannt", "Inconnu"]),
    ("Unicode", ["Unicode", "Unicode", "Unicode", "Unicode"]),
    ("Unione/CSV", ["Merge/CSV", "Combinación/CSV", "Zusammenführen/CSV", "Fusion/CSV"]),
    ("Unità e Griglie", ["Units and Grids", "Unidades y cuadrículas", "Einheiten und Raster", "Unités et grilles"]),
    // text toolbar options (picture 40)
    ("Acceso: ridimensionando il testo le lettere si allungano; spento: il testo mantiene le proporzioni", ["On: resizing the text stretches the letters; off: the text keeps its proportions", "Activado: al redimensionar el texto las letras se estiran; desactivado: el texto mantiene sus proporciones", "An: beim Skalieren werden die Buchstaben gestreckt; aus: der Text behält seine Proportionen", "Activé : redimensionner le texte étire les lettres ; désactivé : le texte garde ses proportions"]),
    ("Allinea X", ["Align X", "Alinear X", "X ausrichten", "Aligner X"]),
    ("Allinea Y", ["Align Y", "Alinear Y", "Y ausrichten", "Aligner Y"]),
    ("Alto", ["Top", "Arriba", "Oben", "Haut"]),
    ("Basso", ["Bottom", "Abajo", "Unten", "Bas"]),
    ("Centrale", ["Center", "Centro", "Mitte", "Centre"]),
    ("Corsivo", ["Italic", "Cursiva", "Kursiv", "Italique"]),
    ("Destra", ["Right", "Derecha", "Rechts", "Droite"]),
    ("Distorsione", ["Distort", "Distorsionar", "Verzerren", "Déformer"]),
    ("Grassetto", ["Bold", "Negrita", "Fett", "Gras"]),
    ("Maiuscolo", ["Upper case", "Mayúsculas", "Großbuchstaben", "Majuscules"]),
    ("Saldato", ["Welded", "Soldado", "Verschweißt", "Soudé"]),
    ("Si somma al contatore o alla riga CSV per questo testo", ["Added to the counter or CSV row for this text", "Se suma al contador o a la fila CSV para este texto", "Wird für diesen Text zum Zähler oder zur CSV-Zeile addiert", "S'ajoute au compteur ou à la ligne CSV pour ce texte"]),
    ("Sinistra", ["Left", "Izquierda", "Links", "Gauche"]),
    // variable text explanation
    ("Testo variabile: il testo è un modello che RayEtch riempie da solo a ogni lavoro.\nData/Ora: la data e l'ora attuali (es. dd/MM/yyyy hh:mm; il testo fisso va tra apici, es. 'Lotto' dd/MM).\nNumero di serie: un numero che cresce a ogni lavoro (es. 0dddd → 0001, 0002…).\nUnione/CSV: una colonna della riga attuale di un file CSV (%0 la prima, %1 la seconda…).\nContatore e file CSV si impostano nella scheda Testo variabile.", ["Variable text: the text is a pattern RayEtch fills in by itself for each job.\nDate/Time: the current date and time (e.g. dd/MM/yyyy hh:mm; fixed text goes in quotes, e.g. 'Batch' dd/MM).\nSerial number: a number that goes up with each job (e.g. 0dddd → 0001, 0002…).\nMerge/CSV: a column of the current row of a CSV file (%0 the first, %1 the second…).\nThe counter and the CSV file are set in the Variable text tab.", "Texto variable: el texto es un modelo que RayEtch rellena solo en cada trabajo.\nFecha/Hora: la fecha y hora actuales (p. ej. dd/MM/yyyy hh:mm; el texto fijo va entre comillas, p. ej. 'Lote' dd/MM).\nNúmero de serie: un número que crece en cada trabajo (p. ej. 0dddd → 0001, 0002…).\nCombinación/CSV: una columna de la fila actual de un archivo CSV (%0 la primera, %1 la segunda…).\nEl contador y el archivo CSV se ajustan en la pestaña Texto variable.", "Variabler Text: der Text ist ein Muster, das RayEtch bei jedem Auftrag selbst ausfüllt.\nDatum/Uhrzeit: aktuelles Datum und Uhrzeit (z. B. dd/MM/yyyy hh:mm; fester Text in Anführungszeichen, z. B. 'Charge' dd/MM).\nSeriennummer: eine Zahl, die bei jedem Auftrag steigt (z. B. 0dddd → 0001, 0002…).\nZusammenführen/CSV: eine Spalte der aktuellen Zeile einer CSV-Datei (%0 die erste, %1 die zweite…).\nZähler und CSV-Datei werden im Reiter Variabler Text eingestellt.", "Texte variable : le texte est un modèle que RayEtch remplit tout seul à chaque travail.\nDate/Heure : la date et l'heure actuelles (ex. dd/MM/yyyy hh:mm ; le texte fixe se met entre apostrophes, ex. 'Lot' dd/MM).\nNuméro de série : un nombre qui augmente à chaque travail (ex. 0dddd → 0001, 0002…).\nFusion/CSV : une colonne de la ligne actuelle d'un fichier CSV (%0 la première, %1 la deuxième…).\nLe compteur et le fichier CSV se règlent dans l'onglet Texte variable."]),
    // short label for the text bar's Offset
    ("Offset testo", ["Offset", "Despl.", "Versatz", "Décalage"]),
    // text on a path
    ("Testo applicato al tracciato: trascinalo per farlo scorrere lungo il tracciato", ["Text applied to the path: drag it to slide it along the path", "Texto aplicado al trazado: arrástralo para deslizarlo a lo largo del trazado", "Text auf Pfad angewendet: ziehen, um ihn entlang des Pfads zu verschieben", "Texte appliqué au tracé : faites-le glisser pour le déplacer le long du tracé"]),
    ("Sposta il testo lungo il tracciato (si può anche trascinare il testo)", ["Moves the text along the path (you can also drag the text)", "Mueve el texto a lo largo del trazado (también se puede arrastrar el texto)", "Verschiebt den Text entlang des Pfads (der Text lässt sich auch ziehen)", "Déplace le texte le long du tracé (on peut aussi faire glisser le texte)"]),
    // Finestra menu (picture 41)
    ("- Reticolo / Liscio", ["- Wireframe / Smooth", "- Malla / Suave", "- Drahtgitter / Glatt", "- Filaire / Lisse"]),
    ("- Reticolo / Spesso", ["- Wireframe / Thick", "- Malla / Grueso", "- Drahtgitter / Dick", "- Filaire / Épais"]),
    ("- Riempimento / Spesso", ["- Filled / Thick", "- Relleno / Grueso", "- Gefüllt / Dick", "- Rempli / Épais"]),
    ("- Riempimento / Uniforme", ["- Filled / Smooth", "- Relleno / Suave", "- Gefüllt / Glatt", "- Rempli / Lisse"]),
    ("Attiva / disattiva Wireframe / Riempito", ["Toggle Wireframe / Filled", "Alternar malla / relleno", "Drahtgitter / Gefüllt umschalten", "Basculer filaire / rempli"]),
    ("Attiva/disattiva pannelli laterali", ["Toggle side panels", "Mostrar/ocultar paneles laterales", "Seitenleisten ein/aus", "Afficher/masquer les panneaux latéraux"]),
    ("Disponi (lungo)", ["Arrange (long)", "Disponer (largo)", "Anordnen (lang)", "Disposer (long)"]),
    ("Aggancio pannelli", ["Docking", "Acoplar", "Andocken", "Ancrage"]),
    ("Modificatori", ["Modifiers", "Modificadores", "Modifikatoren", "Modificateurs"]),
    ("Modifiche numeriche", ["Numeric edits", "Ediciones numéricas", "Numerische Bearbeitung", "Modifications numériques"]),
    ("Opzioni testo", ["Text options", "Opciones de texto", "Textoptionen", "Options de texte"]),
    ("Principale", ["Main", "Principal", "Haupt", "Principale"]),
    ("Reimposta layout predefinito", ["Reset to default layout", "Restablecer diseño predeterminado", "Standardlayout wiederherstellen", "Rétablir la disposition par défaut"]),
    ("Stile visualizzazione:", ["Display style:", "Estilo de visualización:", "Anzeigestil:", "Style d'affichage :"]),
    ("Strumenti di creazione", ["Creation tools", "Herramientas de creación", "Erstellungswerkzeuge", "Outils de création"]),
    ("Tavolozza colori", ["Color palette", "Paleta de colores", "Farbpalette", "Palette de couleurs"]),
    ("Zoom avanti", ["Zoom in", "Acercar", "Vergrößern", "Zoom avant"]),
    ("Zoom indietro", ["Zoom out", "Alejar", "Verkleinern", "Zoom arrière"]),
    ("Zoom pagina", ["Zoom to page", "Ajustar a la página", "Auf Seite zoomen", "Zoom sur la page"]),
    ("Zoom sulla selezione", ["Zoom to selection", "Ajustar a la selección", "Auf Auswahl zoomen", "Zoom sur la sélection"]),
    ("Libreria artistica", ["Art library", "Biblioteca de arte", "Kunstbibliothek", "Bibliothèque artistique"]),
    ("Telecamera Stampa e taglia (Labs)", ["Camera print and cut (Labs)", "Cámara imprimir y cortar (Labs)", "Kamera Drucken und Schneiden (Labs)", "Caméra imprimer et découper (Labs)"]),
    ("Telecamere/Sovrapposizioni", ["Cameras/Overlays", "Cámaras/Superposiciones", "Kameras/Überlagerungen", "Caméras/Superpositions"]),
    ("Elenco file", ["File list", "Lista de archivos", "Dateiliste", "Liste des fichiers"]),
    ("Macro", ["Macros", "Macros", "Makros", "Macros"]),
    ("Pagine", ["Pages", "Páginas", "Seiten", "Pages"]),
    // Finestra submenu
    ("Stile visualizzazione", ["Display style", "Estilo de visualización", "Anzeigestil", "Style d'affichage"]),
    // Modifica nodi tool (pictures 22-32)
    ("Fai clic per allineare le forme attualmente selezionate all'asse più vicino alla linea su cui si è fatto clic (oppure premi il tasto A)", ["Click to align the selected shapes to the axis nearest the line you clicked (or press A)", "Haz clic para alinear las formas seleccionadas al eje más cercano a la línea pulsada (o pulsa A)", "Klicken, um die gewählten Formen an der Achse auszurichten, die der angeklickten Linie am nächsten ist (oder A drücken)", "Cliquez pour aligner les formes sélectionnées sur l'axe le plus proche de la ligne cliquée (ou appuyez sur A)"]),
    ("Fai clic per convertire un nodo liscio in un angolo (oppure premi il tasto C)", ["Click to convert a smooth node to a corner (or press C)", "Haz clic para convertir un nodo suave en esquina (o pulsa C)", "Klicken, um einen glatten Knoten in eine Ecke umzuwandeln (oder C drücken)", "Cliquez pour convertir un nœud lisse en angle (ou appuyez sur C)"]),
    ("Fai clic per convertire una curva in una linea (oppure premi il tasto L)", ["Click to convert a curve to a line (or press L)", "Haz clic para convertir una curva en línea (o pulsa L)", "Klicken, um eine Kurve in eine Linie umzuwandeln (oder L drücken)", "Cliquez pour convertir une courbe en ligne (ou appuyez sur L)"]),
    ("Fai clic per convertire una linea in una curva (oppure premi il tasto S)", ["Click to convert a line to a curve (or press S)", "Haz clic para convertir una línea en curva (o pulsa S)", "Klicken, um eine Linie in eine Kurve umzuwandeln (oder S drücken)", "Cliquez pour convertir une ligne en courbe (ou appuyez sur S)"]),
    ("Fai clic per eliminare un nodo esistente (oppure premi il tasto D)", ["Click to delete an existing node (or press D)", "Haz clic para eliminar un nodo existente (o pulsa D)", "Klicken, um einen vorhandenen Knoten zu löschen (oder D drücken)", "Cliquez pour supprimer un nœud existant (ou appuyez sur D)"]),
    ("Fai clic per eliminare una linea o curva esistente (oppure premi il tasto D)", ["Click to delete an existing line or curve (or press D)", "Haz clic para eliminar una línea o curva existente (o pulsa D)", "Klicken, um eine vorhandene Linie oder Kurve zu löschen (oder D drücken)", "Cliquez pour supprimer une ligne ou courbe existante (ou appuyez sur D)"]),
    ("Fai clic per lisciare un nodo esistente (oppure premi il tasto S)", ["Click to smooth an existing node (or press S)", "Haz clic para suavizar un nodo existente (o pulsa S)", "Klicken, um einen vorhandenen Knoten zu glätten (oder S drücken)", "Cliquez pour lisser un nœud existant (ou appuyez sur S)"]),
    ("Fai clic per selezionare forme o nodi", ["Click to select shapes or nodes", "Haz clic para seleccionar formas o nodos", "Klicken, um Formen oder Knoten auszuwählen", "Cliquez pour sélectionner des formes ou des nœuds"]),
    ("Fai clic per spezzare una forma a livello di un nodo (oppure premi il tasto B)", ["Click to break a shape at a node (or press B)", "Haz clic para romper una forma en un nodo (o pulsa B)", "Klicken, um eine Form an einem Knoten aufzutrennen (oder B drücken)", "Cliquez pour couper une forme au niveau d'un nœud (ou appuyez sur B)"]),
    ("Fai clic su una linea o curva per inserire un nuovo nodo (oppure premi il tasto I)", ["Click a line or curve to insert a new node (or press I)", "Haz clic en una línea o curva para insertar un nodo nuevo (o pulsa I)", "Auf eine Linie oder Kurve klicken, um einen neuen Knoten einzufügen (oder I drücken)", "Cliquez sur une ligne ou une courbe pour insérer un nouveau nœud (ou appuyez sur I)"]),
    ("Modifica nodi: fai clic su una forma per vederne i nodi", ["Edit nodes: click a shape to see its nodes", "Editar nodos: haz clic en una forma para ver sus nodos", "Knoten bearbeiten: auf eine Form klicken, um ihre Knoten zu sehen", "Modifier les nœuds : cliquez sur une forme pour voir ses nœuds"]),
    ("Modifica nodi: trascina nodi, maniglie o linee · tasti S L C D I M B A (vedi la barra a sinistra)", ["Edit nodes: drag nodes, handles or lines · keys S L C D I M B A (see the bar on the left)", "Editar nodos: arrastra nodos, manejadores o líneas · teclas S L C D I M B A (ver la barra a la izquierda)", "Knoten bearbeiten: Knoten, Griffe oder Linien ziehen · Tasten S L C D I M B A (siehe Leiste links)", "Modifier les nœuds : faites glisser nœuds, poignées ou lignes · touches S L C D I M B A (voir la barre à gauche)"]),
    ("Modifica nodi\nS  Leviga nodo o linea\nL  Converti curva in linea\nC  Converti nodo in angolo\nD  Elimina nodo o linea\nI  Inserisci punto nodo\nM  Inserisci nodo nel punto medio\nB  Interrompi forma in un punto\nA  Allinea la selezione", ["Edit nodes\nS  Smooth node or line\nL  Convert curve to line\nC  Convert node to corner\nD  Delete node or line\nI  Insert node point\nM  Insert node at midpoint\nB  Break shape at a point\nA  Align the selection", "Editar nodos\nS  Suavizar nodo o línea\nL  Convertir curva en línea\nC  Convertir nodo en esquina\nD  Eliminar nodo o línea\nI  Insertar punto de nodo\nM  Insertar nodo en el punto medio\nB  Romper forma en un punto\nA  Alinear la selección", "Knoten bearbeiten\nS  Knoten oder Linie glätten\nL  Kurve in Linie umwandeln\nC  Knoten in Ecke umwandeln\nD  Knoten oder Linie löschen\nI  Knotenpunkt einfügen\nM  Knoten in der Mitte einfügen\nB  Form an einem Punkt trennen\nA  Auswahl ausrichten", "Modifier les nœuds\nS  Lisser le nœud ou la ligne\nL  Convertir la courbe en ligne\nC  Convertir le nœud en angle\nD  Supprimer le nœud ou la ligne\nI  Insérer un point de nœud\nM  Insérer un nœud au milieu\nB  Couper la forme en un point\nA  Aligner la sélection"]),
    // start point and corner tools (pictures 42-43)
    ("Imposta il punto iniziale della forma (⇧ + Fai clic per invertire la direzione, ⌘ + Fai clic per ripristinare il valore predefinito)", ["Set the shape's start point (⇧ + click to reverse the direction, ⌘ + click to restore the default)", "Fijar el punto inicial de la forma (⇧ + clic para invertir la dirección, ⌘ + clic para restaurar el valor predeterminado)", "Startpunkt der Form festlegen (⇧ + Klick kehrt die Richtung um, ⌘ + Klick stellt den Standard wieder her)", "Définir le point de départ de la forme (⇧ + clic pour inverser le sens, ⌘ + clic pour rétablir la valeur par défaut)"]),
    ("Arrotonda angoli", ["Round corners", "Redondear esquinas", "Ecken abrunden", "Arrondir les angles"]),
    ("Fai clic sugli angoli per arrotondarli", ["Click corners to round them", "Haz clic en las esquinas para redondearlas", "Ecken anklicken, um sie abzurunden", "Cliquez sur les angles pour les arrondir"]),
    ("Imposta il punto iniziale della forma", ["Set shape start point", "Fijar punto inicial de la forma", "Startpunkt der Form festlegen", "Définir le point de départ de la forme"]),
    ("Raggio:", ["Radius:", "Radio:", "Radius:", "Rayon :"]),
    ("Angolo arrotondato", ["Corner rounded", "Esquina redondeada", "Ecke abgerundet", "Angle arrondi"]),
    ("Punto iniziale impostato", ["Start point set", "Punto inicial fijado", "Startpunkt festgelegt", "Point de départ défini"]),
    ("Punto iniziale ripristinato", ["Start point restored", "Punto inicial restaurado", "Startpunkt zurückgesetzt", "Point de départ rétabli"]),
    ("Questo punto non è un angolo da arrotondare", ["This point is not a corner to round", "Este punto no es una esquina para redondear", "Dieser Punkt ist keine abzurundende Ecke", "Ce point n'est pas un angle à arrondir"]),
    // rounded corners restored or changed
    ("Fai clic sugli angoli per arrotondarli (su un angolo arrotondato: con lo stesso raggio torna com'era, con un altro raggio cambia)", ["Click corners to round them (on a rounded corner: the same radius puts it back, another radius changes it)", "Haz clic en las esquinas para redondearlas (en una esquina redondeada: el mismo radio la restaura, otro radio la cambia)", "Ecken anklicken, um sie abzurunden (an einer abgerundeten Ecke: gleicher Radius stellt sie wieder her, ein anderer ändert sie)", "Cliquez sur les angles pour les arrondir (sur un angle arrondi : le même rayon le rétablit, un autre rayon le modifie)"]),
    ("Angolo ripristinato", ["Corner restored", "Esquina restaurada", "Ecke wiederhergestellt", "Angle rétabli"]),
    ("Raggio dell'angolo cambiato", ["Corner radius changed", "Radio de la esquina cambiado", "Eckenradius geändert", "Rayon de l'angle modifié"]),
    // page tabs (picture 44)
    ("Aggiungi una pagina", ["Add a page", "Añadir una página", "Seite hinzufügen", "Ajouter une page"]),
    ("Duplica la pagina corrente", ["Duplicate the current page", "Duplicar la página actual", "Aktuelle Seite duplizieren", "Dupliquer la page actuelle"]),
    ("Elimina la pagina corrente", ["Delete the current page", "Eliminar la página actual", "Aktuelle Seite löschen", "Supprimer la page actuelle"]),
    ("Fai clic per mostrare la pagina, doppio clic per rinominarla", ["Click to show the page, double-click to rename it", "Haz clic para mostrar la página, doble clic para renombrarla", "Klicken zeigt die Seite, Doppelklick benennt sie um", "Cliquez pour afficher la page, double-cliquez pour la renommer"]),
    ("Pagina {}", ["Page {}", "Página {}", "Seite {}", "Page {}"]),
    // graphics card (About)
    ("Grafica:", ["Graphics:", "Gráficos:", "Grafik:", "Graphismes :"]),
    // quick nest into a target rectangle (picture 45)
    ("Seleziona una o più forme da incorporare nel rettangolo di destinazione.", ["Select one or more shapes to nest into the target rectangle.", "Selecciona una o más formas para anidar en el rectángulo de destino.", "Wähle eine oder mehrere Formen zum Verschachteln im Zielrechteck.", "Sélectionnez une ou plusieurs formes à imbriquer dans le rectangle cible."]),
    ("Incorporamento: {} di {} oggetti nel rettangolo di destinazione (gli altri non entrano).", ["Nesting: {} of {} objects in the target rectangle (the others don't fit).", "Anidado: {} de {} objetos en el rectángulo de destino (los demás no caben).", "Verschachtelung: {} von {} Objekten im Zielrechteck (die anderen passen nicht).", "Imbrication : {} sur {} objets dans le rectangle cible (les autres ne rentrent pas)."]),
    ("Le parti si incastrano secondo la loro forma reale, dalla più grande, in alto a sinistra. Se tra le forme selezionate c'è un rettangolo, le altre vanno dentro di esso; altrimenti nell'area di lavoro. I fori interni restano vuoti.", ["Parts fit together by their real shape, biggest first, from the top left. If a rectangle is among the selected shapes, the others go inside it; otherwise into the work area. Inner holes stay empty.", "Las piezas encajan según su forma real, de la más grande, desde arriba a la izquierda. Si entre las formas seleccionadas hay un rectángulo, las demás van dentro de él; si no, en el área de trabajo. Los agujeros interiores quedan vacíos.", "Die Teile werden nach ihrer echten Form verschachtelt, das größte zuerst, von oben links. Ist unter den ausgewählten Formen ein Rechteck, kommen die anderen hinein; sonst in den Arbeitsbereich. Innere Löcher bleiben leer.", "Les pièces s'emboîtent selon leur forme réelle, la plus grande d'abord, en haut à gauche. Si un rectangle fait partie des formes sélectionnées, les autres vont à l'intérieur ; sinon dans la zone de travail. Les trous intérieurs restent vides."]),
    ("Incorpora selezione nella destinazione (⇧⌘N)", ["Nest selection into target (⇧⌘N)", "Anidar la selección en el destino (⇧⌘N)", "Auswahl im Ziel verschachteln (⇧⌘N)", "Imbriquer la sélection dans la cible (⇧⌘N)"]),
    // nesting window and true nest progress (pictures 45-46)
    ("Ancora {} s", ["{} s left", "Quedan {} s", "Noch {} s", "Encore {} s"]),
    ("Blocca gli oggetti interni", ["Lock inner objects", "Bloquear objetos interiores", "Innere Objekte sperren", "Verrouiller les objets intérieurs"]),
    ("Blocca gli oggetti per la rotazione", ["Lock objects for rotation", "Bloquear la rotación de los objetos", "Objekte für Drehung sperren", "Verrouiller la rotation des objets"]),
    ("Buffer di bordo:", ["Edge buffer:", "Margen de borde:", "Randabstand:", "Marge de bord :"]),
    ("Cerca disposizioni migliori fino al tempo indicato; puoi interrompere prima", ["Looks for better layouts until the time given; you can stop it earlier", "Busca disposiciones mejores hasta el tiempo indicado; puedes detenerlo antes", "Sucht bis zur angegebenen Zeit nach besseren Anordnungen; du kannst früher abbrechen", "Cherche de meilleures dispositions jusqu'au temps indiqué ; vous pouvez arrêter avant"]),
    ("Di quanto l'incorporamento vero può ruotare gli oggetti", ["How far the true nest may turn objects", "Cuánto puede girar los objetos el anidado real", "Wie weit die echte Verschachtelung Objekte drehen darf", "De combien l'imbrication réelle peut tourner les objets"]),
    ("Disposizioni provate: {}", ["Layouts tried: {}", "Disposiciones probadas: {}", "Getestete Anordnungen: {}", "Dispositions essayées : {}"]),
    ("Distanza minima tra gli oggetti e il bordo del foglio o dell'area di lavoro", ["Minimum distance from objects to the edge of the sheet or work area", "Distancia mínima entre los objetos y el borde de la hoja o del área de trabajo", "Mindestabstand zwischen Objekten und dem Rand des Blatts oder Arbeitsbereichs", "Distance minimale entre les objets et le bord de la feuille ou de la zone de travail"]),
    ("Ferma la ricerca e tieni la disposizione migliore trovata", ["Stop searching and keep the best layout found", "Detiene la búsqueda y conserva la mejor disposición encontrada", "Suche beenden und die beste gefundene Anordnung behalten", "Arrête la recherche et garde la meilleure disposition trouvée"]),
    ("Gli oggetti interni si spostano con l'oggetto che li circonda", ["Inner objects move with the object surrounding them", "Los objetos interiores se mueven con el objeto que los rodea", "Innere Objekte bewegen sich mit dem Objekt, das sie umgibt", "Les objets intérieurs se déplacent avec l'objet qui les entoure"]),
    ("Gli oggetti piccoli possono finire dentro i fori di quelli tagliati più grandi (non nelle incisioni né nel testo)", ["Small objects may go inside the holes of bigger cut ones (not in engravings or text)", "Los objetos pequeños pueden ir dentro de los agujeros de los cortados más grandes (no en grabados ni en texto)", "Kleine Objekte dürfen in die Löcher größerer geschnittener Objekte (nicht in Gravuren oder Text)", "Les petits objets peuvent aller dans les trous des grands objets découpés (pas dans les gravures ni le texte)"]),
    ("Gli oggetti si incastrano secondo la loro forma reale", ["Objects fit together by their real shape", "Los objetos encajan según su forma real", "Objekte werden nach ihrer echten Form verschachtelt", "Les objets s'emboîtent selon leur forme réelle"]),
    ("Gli oggetti vengono incorporati nell'orientamento originale", ["Objects will be nested in their original orientation", "Los objetos se anidan en su orientación original", "Objekte werden in ihrer ursprünglichen Ausrichtung verschachtelt", "Les objets sont imbriqués dans leur orientation d'origine"]),
    ("Incorpora gli oggetti rimanenti in un altro foglio", ["Nest the remaining objects on another sheet", "Anida los objetos restantes en otra hoja", "Verbleibende Objekte auf einem weiteren Blatt verschachteln", "Imbrique les objets restants sur une autre feuille"]),
    ("Incorporamento annullato", ["Nesting cancelled", "Anidado cancelado", "Verschachtelung abgebrochen", "Imbrication annulée"]),
    ("Incorporamento fatto: {} oggetti su {} pagine.", ["Nesting done: {} objects on {} pages.", "Anidado hecho: {} objetos en {} páginas.", "Verschachtelung fertig: {} Objekte auf {} Seiten.", "Imbrication terminée : {} objets sur {} pages."]),
    ("Incorporamento fatto: {} oggetti, materiale risparmiato {}%.", ["Nesting done: {} objects, material saved {}%.", "Anidado hecho: {} objetos, material ahorrado {}%.", "Verschachtelung fertig: {} Objekte, Material gespart {}%.", "Imbrication terminée : {} objets, matière économisée {} %."]),
    ("Incorporamento rapido", ["Quick nest", "Anidado rápido", "Schnelle Verschachtelung", "Imbrication rapide"]),
    ("Incorporamento vero", ["True nest", "Anidado real", "Echte Verschachtelung", "Imbrication réelle"]),
    ("Incorporamento: nessun oggetto entra nell'area.", ["Nesting: no object fits the area.", "Anidado: ningún objeto cabe en el área.", "Verschachtelung: kein Objekt passt in den Bereich.", "Imbrication : aucun objet ne tient dans la zone."]),
    ("Incorporamento: {} di {} oggetti (gli altri non entrano).", ["Nesting: {} of {} objects (the others don't fit).", "Anidado: {} de {} objetos (los demás no caben).", "Verschachtelung: {} von {} Objekten (die anderen passen nicht).", "Imbrication : {} sur {} objets (les autres ne rentrent pas)."]),
    ("Interrompi", ["Stop", "Detener", "Anhalten", "Arrêter"]),
    ("Materiale risparmiato: {}%", ["Material saved: {}%", "Material ahorrado: {}%", "Material gespart: {}%", "Matière économisée : {} %"]),
    ("Multipagina", ["Multipage", "Multipágina", "Mehrseitig", "Multipage"]),
    ("Ogni 15°", ["Every 15°", "Cada 15°", "Alle 15°", "Tous les 15°"]),
    ("Ogni 180°", ["Every 180°", "Cada 180°", "Alle 180°", "Tous les 180°"]),
    ("Ogni oggetto occupa il rettangolo più piccolo che lo contiene: velocissimo", ["Each object takes the smallest rectangle holding it: very fast", "Cada objeto ocupa el rectángulo más pequeño que lo contiene: rapidísimo", "Jedes Objekt belegt das kleinste Rechteck, das es enthält: sehr schnell", "Chaque objet occupe le plus petit rectangle qui le contient : très rapide"]),
    ("Orientamenti consentiti:", ["Allowed orientations:", "Orientaciones permitidas:", "Erlaubte Ausrichtungen:", "Orientations autorisées :"]),
    ("Ottimizza:", ["Optimize:", "Optimizar:", "Optimieren:", "Optimiser :"]),
    ("Posizionati: {} / {}", ["Placed: {} / {}", "Colocados: {} / {}", "Platziert: {} / {}", "Placés : {} / {}"]),
    ("Posizionati: {} / {}   Pagine: {}", ["Placed: {} / {}   Pages: {}", "Colocados: {} / {}   Páginas: {}", "Platziert: {} / {}   Seiten: {}", "Placés : {} / {}   Pages : {}"]),
    ("Preparazione delle forme…", ["Preparing the shapes…", "Preparando las formas…", "Formen werden vorbereitet…", "Préparation des formes…"]),
    ("Rapido: RayEtch prova più strategie di impacchettamento e tiene la più compatta. Se tra le forme selezionate c'è un rettangolo, gli altri oggetti vanno dentro di esso; altrimenti nell'area di lavoro. Le forme non selezionate già nell'area vengono evitate.", ["Quick: RayEtch tries several packing strategies and keeps the tightest. If a rectangle is among the selected shapes, the other objects go inside it; otherwise into the work area. Unselected shapes already in the area are kept clear of.", "Rápido: RayEtch prueba varias estrategias de empaquetado y conserva la más compacta. Si entre las formas seleccionadas hay un rectángulo, los demás objetos van dentro de él; si no, en el área de trabajo. Se evitan las formas no seleccionadas que ya están en el área.", "Schnell: RayEtch probiert mehrere Packstrategien und behält die kompakteste. Ist unter den ausgewählten Formen ein Rechteck, kommen die anderen Objekte hinein; sonst in den Arbeitsbereich. Nicht ausgewählte Formen im Bereich werden ausgespart.", "Rapide : RayEtch essaie plusieurs stratégies de rangement et garde la plus compacte. Si un rectangle fait partie des formes sélectionnées, les autres objets vont dedans ; sinon dans la zone de travail. Les formes non sélectionnées déjà dans la zone sont évitées."]),
    ("Riempimento:", ["Padding:", "Relleno:", "Abstand:", "Espacement :"]),
    ("Spazio lasciato tra gli oggetti incorporati", ["Space kept between nested objects", "Espacio que se deja entre los objetos anidados", "Abstand zwischen den verschachtelten Objekten", "Espace laissé entre les objets imbriqués"]),
    ("Usa i fori delle forme", ["Use the shapes' holes", "Usar los agujeros de las formas", "Löcher der Formen nutzen", "Utiliser les trous des formes"]),
    ("Vero: RayEtch cerca su tutti i core del processore e mostra la disposizione migliore man mano che la trova. Se tra le forme selezionate c'è un rettangolo, gli altri oggetti vanno dentro di esso; altrimenti nell'area di lavoro. Le forme non selezionate già nell'area vengono evitate.", ["True: RayEtch searches on every processor core and shows the best layout as it finds it. If a rectangle is among the selected shapes, the other objects go inside it; otherwise into the work area. Unselected shapes already in the area are kept clear of.", "Real: RayEtch busca en todos los núcleos del procesador y muestra la mejor disposición a medida que la encuentra. Si entre las formas seleccionadas hay un rectángulo, los demás objetos van dentro de él; si no, en el área de trabajo. Se evitan las formas no seleccionadas que ya están en el área.", "Echt: RayEtch sucht auf allen Prozessorkernen und zeigt die beste Anordnung, sobald es sie findet. Ist unter den ausgewählten Formen ein Rechteck, kommen die anderen Objekte hinein; sonst in den Arbeitsbereich. Nicht ausgewählte Formen im Bereich werden ausgespart.", "Réelle : RayEtch cherche sur tous les cœurs du processeur et montre la meilleure disposition au fur et à mesure. Si un rectangle fait partie des formes sélectionnées, les autres objets vont dedans ; sinon dans la zone de travail. Les formes non sélectionnées déjà dans la zone sont évitées."]),
    ("{} secondi", ["{} seconds", "{} segundos", "{} Sekunden", "{} secondes"]),
    // nesting sheet, orientation steps and search times (pictures 47-48)
    ("Accurato (4 min)", ["Thorough (4 min)", "Exhaustivo (4 min)", "Gründlich (4 Min.)", "Approfondi (4 min)"]),
    ("Area di lavoro ({} × {} mm)", ["Work area ({} × {} mm)", "Área de trabajo ({} × {} mm)", "Arbeitsbereich ({} × {} mm)", "Zone de travail ({} × {} mm)"]),
    ("Compatto (45 s)", ["Compact (45 s)", "Compacto (45 s)", "Kompakt (45 s)", "Compact (45 s)"]),
    ("Foglio", ["Sheet", "Hoja", "Blatt", "Feuille"]),
    ("Il passo con cui le forme vengono ruotate per cercare l'incastro: 90° prova 4 posizioni, 15° ne prova 24, 1° ne prova 360. Più il passo è piccolo, più l'incastro è stretto ma più tempo serve. Con «Blocca gli oggetti per la rotazione» le forme non ruotano.", ["The step shapes are turned by while looking for a fit: 90° tries 4 positions, 15° tries 24, 1° tries 360. The smaller the step, the tighter the fit, but the longer it takes. With \"Lock objects for rotation\" shapes don't turn.", "El paso con el que se giran las formas para buscar el encaje: 90° prueba 4 posiciones, 15° prueba 24, 1° prueba 360. Cuanto menor es el paso, más ajustado el encaje, pero más tiempo hace falta. Con «Bloquear la rotación de los objetos» las formas no giran.", "Der Schritt, um den Formen bei der Suche nach einer Passung gedreht werden: 90° probiert 4 Lagen, 15° probiert 24, 1° probiert 360. Je kleiner der Schritt, desto enger die Passung, aber desto länger dauert es. Mit „Objekte für Drehung sperren“ drehen sich Formen nicht.", "Le pas dont les formes sont tournées pour chercher l'emboîtement : 90° essaie 4 positions, 15° en essaie 24, 1° en essaie 360. Plus le pas est petit, plus l'emboîtement est serré, mais plus il faut de temps. Avec « Verrouiller la rotation des objets », les formes ne tournent pas."]),
    ("Il rettangolo selezionato è il foglio: le altre forme vengono incorporate dentro di esso.", ["The selected rectangle is the sheet: the other shapes are nested inside it.", "El rectángulo seleccionado es la hoja: las demás formas se anidan dentro de él.", "Das ausgewählte Rechteck ist das Blatt: Die anderen Formen werden darin verschachtelt.", "Le rectangle sélectionné est la feuille : les autres formes sont imbriquées à l'intérieur."]),
    ("Le forme vanno nell'area di lavoro; il rettangolo selezionato è trattato come un pezzo.", ["The shapes go into the work area; the selected rectangle is treated as a part.", "Las formas van al área de trabajo; el rectángulo seleccionado se trata como una pieza.", "Die Formen kommen in den Arbeitsbereich; das ausgewählte Rechteck wird als Teil behandelt.", "Les formes vont dans la zone de travail ; le rectangle sélectionné est traité comme une pièce."]),
    ("Nessun rettangolo selezionato: le forme vanno nell'area di lavoro. Per usare un foglio, disegna un rettangolo grande come il foglio e selezionalo insieme alle forme.", ["No rectangle selected: the shapes go into the work area. To use a sheet, draw a rectangle as big as the sheet and select it together with the shapes.", "Ningún rectángulo seleccionado: las formas van al área de trabajo. Para usar una hoja, dibuja un rectángulo del tamaño de la hoja y selecciónalo junto con las formas.", "Kein Rechteck ausgewählt: Die Formen kommen in den Arbeitsbereich. Um ein Blatt zu nutzen, zeichne ein Rechteck so groß wie das Blatt und wähle es zusammen mit den Formen aus.", "Aucun rectangle sélectionné : les formes vont dans la zone de travail. Pour utiliser une feuille, dessinez un rectangle de la taille de la feuille et sélectionnez-le avec les formes."]),
    ("Quanto a lungo cercare disposizioni migliori: più tempo, più disposizioni provate. Si ferma prima se non trova più miglioramenti, e puoi interromperlo quando vuoi.", ["How long to look for better layouts: more time, more layouts tried. It stops earlier when it finds no more improvements, and you can stop it whenever you like.", "Cuánto tiempo buscar disposiciones mejores: más tiempo, más disposiciones probadas. Se detiene antes si no encuentra más mejoras, y puedes detenerlo cuando quieras.", "Wie lange nach besseren Anordnungen gesucht wird: mehr Zeit, mehr getestete Anordnungen. Es hört früher auf, wenn es keine Verbesserungen mehr findet, und du kannst es jederzeit anhalten.", "Durée de recherche de meilleures dispositions : plus de temps, plus de dispositions essayées. Elle s'arrête plus tôt si elle ne trouve plus d'amélioration, et vous pouvez l'arrêter quand vous voulez."]),
    ("Rapido: RayEtch prova più strategie di impacchettamento e tiene la più compatta. Le forme non selezionate già nel foglio vengono evitate.", ["Quick: RayEtch tries several packing strategies and keeps the tightest. Unselected shapes already on the sheet are kept clear of.", "Rápido: RayEtch prueba varias estrategias de empaquetado y conserva la más compacta. Se evitan las formas no seleccionadas que ya están en la hoja.", "Schnell: RayEtch probiert mehrere Packstrategien und behält die kompakteste. Nicht ausgewählte Formen auf dem Blatt werden ausgespart.", "Rapide : RayEtch essaie plusieurs stratégies de rangement et garde la plus compacte. Les formes non sélectionnées déjà sur la feuille sont évitées."]),
    ("Rettangolo selezionato", ["Selected rectangle", "Rectángulo seleccionado", "Ausgewähltes Rechteck", "Rectangle sélectionné"]),
    ("Rettangolo selezionato ({} × {} mm)", ["Selected rectangle ({} × {} mm)", "Rectángulo seleccionado ({} × {} mm)", "Ausgewähltes Rechteck ({} × {} mm)", "Rectangle sélectionné ({} × {} mm)"]),
    ("Standard (1,5 min)", ["Standard (1.5 min)", "Estándar (1,5 min)", "Standard (1,5 Min.)", "Standard (1,5 min)"]),
    ("Veloce (15 s)", ["Express (15 s)", "Exprés (15 s)", "Express (15 s)", "Express (15 s)"]),
    ("Vero: RayEtch cerca su tutti i core del processore e mostra la disposizione migliore man mano che la trova. Le forme non selezionate già nel foglio vengono evitate.", ["True: RayEtch searches on every processor core and shows the best layout as it finds it. Unselected shapes already on the sheet are kept clear of.", "Real: RayEtch busca en todos los núcleos del procesador y muestra la mejor disposición a medida que la encuentra. Se evitan las formas no seleccionadas que ya están en la hoja.", "Echt: RayEtch sucht auf allen Prozessorkernen und zeigt die beste Anordnung, sobald es sie findet. Nicht ausgewählte Formen auf dem Blatt werden ausgespart.", "Réelle : RayEtch cherche sur tous les cœurs du processeur et montre la meilleure disposition au fur et à mesure. Les formes non sélectionnées déjà sur la feuille sont évitées."]),
    // export formats: DXF and AI, modern and legacy
    ("AI legacy (Illustrator 3, PostScript)", ["AI legacy (Illustrator 3, PostScript)", "AI heredado (Illustrator 3, PostScript)", "AI Legacy (Illustrator 3, PostScript)", "AI ancien (Illustrator 3, PostScript)"]),
    ("AI moderno (Illustrator 9 e successivi, compatibile PDF)", ["AI modern (Illustrator 9 and later, PDF compatible)", "AI moderno (Illustrator 9 y posteriores, compatible con PDF)", "AI modern (Illustrator 9 und neuer, PDF-kompatibel)", "AI moderne (Illustrator 9 et suivants, compatible PDF)"]),
    ("DXF legacy (R12, per programmi e macchine vecchie)", ["DXF legacy (R12, for old programs and machines)", "DXF heredado (R12, para programas y máquinas antiguas)", "DXF Legacy (R12, für alte Programme und Maschinen)", "DXF ancien (R12, pour les anciens logiciels et machines)"]),
    ("DXF moderno (AutoCAD 2000 e successivi)", ["DXF modern (AutoCAD 2000 and later)", "DXF moderno (AutoCAD 2000 y posteriores)", "DXF modern (AutoCAD 2000 und neuer)", "DXF moderne (AutoCAD 2000 et suivants)"]),
    ("Esporta…", ["Export…", "Exportar…", "Exportieren…", "Exporter…"]),
    ("Formato", ["Format", "Formato", "Format", "Format"]),
    ("Moderno: per i programmi di oggi. Legacy: per programmi e macchine vecchie che non leggono i formati recenti. Le immagini non vengono esportate.", ["Modern: for today's programs. Legacy: for old programs and machines that don't read recent formats. Pictures are not exported.", "Moderno: para los programas actuales. Heredado: para programas y máquinas antiguas que no leen los formatos recientes. Las imágenes no se exportan.", "Modern: für heutige Programme. Legacy: für alte Programme und Maschinen, die neuere Formate nicht lesen. Bilder werden nicht exportiert.", "Moderne : pour les logiciels actuels. Ancien : pour les anciens logiciels et machines qui ne lisent pas les formats récents. Les images ne sont pas exportées."]),
    ("SVG", ["SVG", "SVG", "SVG", "SVG"]),
    // split text into letters
    ("Seleziona un testo da separare in lettere", ["Select a text to split into letters", "Selecciona un texto para separar en letras", "Wähle einen Text zum Trennen in Buchstaben", "Sélectionnez un texte à séparer en lettres"]),
    ("Separa le lettere", ["Split letters", "Separar letras", "Buchstaben trennen", "Séparer les lettres"]),
    ("Separato in {} lettere", ["Split into {} letters", "Separado en {} letras", "In {} Buchstaben getrennt", "Séparé en {} lettres"]),
    ("Seleziona un testo", ["Select a text", "Selecciona un texto", "Wähle einen Text", "Sélectionnez un texte"]),
    ("Separa lettere", ["Split letters", "Separar letras", "Buchstaben trennen", "Séparer lettres"]),
    ("Trasforma il testo selezionato in un tracciato per ogni lettera, così le lettere si spostano e si modificano una per una", ["Turns the selected text into one path per letter, so the letters can be moved and edited one by one", "Convierte el texto seleccionado en un trazado por letra, para mover y editar las letras una a una", "Wandelt den ausgewählten Text in einen Pfad pro Buchstaben um, damit sich die Buchstaben einzeln verschieben und bearbeiten lassen", "Transforme le texte sélectionné en un tracé par lettre, pour déplacer et modifier les lettres une à une"]),
    // the Sposta menu (picture 33)
    ("Posizione del laser sconosciuta: collega il laser", ["Laser position unknown: connect the laser", "Posición del láser desconocida: conecta el láser", "Laserposition unbekannt: Laser verbinden", "Position du laser inconnue : connectez le laser"]),
    ("Sposta la selezione o il laser", ["Move the selection or the laser", "Mover la selección o el láser", "Auswahl oder Laser bewegen", "Déplacer la sélection ou le laser"]),
    ("Sposta in posizione laser", ["Move to laser position", "Mover a la posición del láser", "Zur Laserposition verschieben", "Déplacer à la position du laser"]),
    ("Sposta il laser nel centro della selezione", ["Move laser to selection center", "Mover el láser al centro de la selección", "Laser zur Mitte der Auswahl bewegen", "Déplacer le laser au centre de la sélection"]),
    ("Sposta il laser nella parte superiore sinistra della selezione", ["Move laser to selection top left", "Mover el láser arriba a la izquierda de la selección", "Laser nach oben links der Auswahl bewegen", "Déplacer le laser en haut à gauche de la sélection"]),
    ("Sposta il laser in alto a destra nella selezione", ["Move laser to selection top right", "Mover el láser arriba a la derecha de la selección", "Laser nach oben rechts der Auswahl bewegen", "Déplacer le laser en haut à droite de la sélection"]),
    ("Sposta il laser nella parte inferiore sinistra della selezione", ["Move laser to selection bottom left", "Mover el láser abajo a la izquierda de la selección", "Laser nach unten links der Auswahl bewegen", "Déplacer le laser en bas à gauche de la sélection"]),
    ("Sposta il laser nella parte inferiore destra della selezione", ["Move laser to selection bottom right", "Mover el láser abajo a la derecha de la selección", "Laser nach unten rechts der Auswahl bewegen", "Déplacer le laser en bas à droite de la sélection"]),
    ("Sposta il laser in cima alla selezione", ["Move laser to selection top", "Mover el láser a la parte superior de la selección", "Laser zur Oberkante der Auswahl bewegen", "Déplacer le laser en haut de la sélection"]),
    ("Sposta il laser nella parte inferiore della selezione", ["Move laser to selection bottom", "Mover el láser a la parte inferior de la selección", "Laser zur Unterkante der Auswahl bewegen", "Déplacer le laser en bas de la sélection"]),
    ("Sposta il laser a sinistra della selezione", ["Move laser to selection left", "Mover el láser a la izquierda de la selección", "Laser zur linken Seite der Auswahl bewegen", "Déplacer le laser à gauche de la sélection"]),
    ("Sposta il laser a destra della selezione", ["Move laser to selection right", "Mover el láser a la derecha de la selección", "Laser zur rechten Seite der Auswahl bewegen", "Déplacer le laser à droite de la sélection"]),
    // zoom to selection, whole drawing without one
    ("Zoom sulla selezione (senza selezione: su tutto il disegno)", ["Zoom to selection (nothing selected: the whole drawing)", "Zoom a la selección (sin selección: todo el dibujo)", "Auf Auswahl zoomen (ohne Auswahl: die ganze Zeichnung)", "Zoom sur la sélection (sans sélection : tout le dessin)"]),
    // xTool project import
    ("Progetto xTool non leggibile: {}", ["xTool project can't be read: {}", "No se puede leer el proyecto xTool: {}", "xTool-Projekt nicht lesbar: {}", "Projet xTool illisible : {}"]),
    ("Il file non sembra un progetto xTool.", ["The file doesn't look like an xTool project.", "El archivo no parece un proyecto xTool.", "Die Datei sieht nicht wie ein xTool-Projekt aus.", "Le fichier ne ressemble pas à un projet xTool."]),
    ("Il progetto xTool non contiene forme vettoriali da importare.", ["The xTool project has no vector shapes to import.", "El proyecto xTool no contiene formas vectoriales para importar.", "Das xTool-Projekt enthält keine Vektorformen zum Importieren.", "Le projet xTool ne contient aucune forme vectorielle à importer."]),
    // LightBurn projects
    ("Progetto LightBurn", ["LightBurn project", "Proyecto LightBurn", "LightBurn-Projekt", "Projet LightBurn"]),
    ("Aperto progetto LightBurn {} ({} forme)", ["Opened LightBurn project {} ({} shapes)", "Proyecto LightBurn abierto {} ({} formas)", "LightBurn-Projekt geöffnet {} ({} Formen)", "Projet LightBurn ouvert {} ({} formes)"]),
    // right-click menu
    ("Aggiungi alla nuova libreria artistica", ["Add to new art library", "Añadir a una nueva biblioteca de arte", "Zu neuer Kunstbibliothek hinzufügen", "Ajouter à une nouvelle bibliothèque artistique"]),
    ("Mostra proprietà", ["Show properties", "Mostrar propiedades", "Eigenschaften anzeigen", "Afficher les propriétés"]),
    // image mask
    ("Rimuovi maschera", ["Remove mask", "Quitar máscara", "Maske entfernen", "Retirer le masque"]),
    ("Maschera rimossa", ["Mask removed", "Máscara quitada", "Maske entfernt", "Masque retiré"]),
    // image mask (2)
    ("Rimuovi maschera dall'immagine", ["Remove image mask", "Quitar la máscara de la imagen", "Bildmaske entfernen", "Retirer le masque de l'image"]),
    ("Ritaglia immagine e separa maschera", ["Crop image and detach mask", "Recortar imagen y separar máscara", "Bild zuschneiden und Maske lösen", "Recadrer l'image et détacher le masque"]),
    ("Immagine ritagliata, maschera separata", ["Image cropped, mask detached", "Imagen recortada, máscara separada", "Bild zugeschnitten, Maske gelöst", "Image recadrée, masque détaché"]),
    ("La maschera non copre l'immagine", ["The mask doesn't cover the image", "La máscara no cubre la imagen", "Die Maske deckt das Bild nicht ab", "Le masque ne couvre pas l'image"]),
    // mask crop
    ("Ritaglia immagine con la maschera", ["Crop image with the mask", "Recortar imagen con la máscara", "Bild mit der Maske zuschneiden", "Recadrer l'image avec le masque"]),
    ("Immagine ritagliata con la maschera", ["Image cropped with the mask", "Imagen recortada con la máscara", "Bild mit der Maske zugeschnitten", "Image recadrée avec le masque"]),
    // image properties
    ("Scala di potenza", ["Power scale", "Escala de potencia", "Leistungsskalierung", "Échelle de puissance"]),
    ("Bloccato", ["Locked", "Bloqueado", "Gesperrt", "Verrouillé"]),
    ("Ottimizza Raggio", ["Enhance radius", "Radio de mejora", "Schärfe-Radius", "Rayon d'amélioration"]),
    ("Ottimizza Quantità", ["Enhance amount", "Cantidad de mejora", "Schärfe-Stärke", "Quantité d'amélioration"]),
    ("Ottimizza rimozione disturbi", ["Enhance denoise", "Reducción de ruido", "Rauschentfernung", "Réduction du bruit"]),
    // adjust image window
    ("Ripristina tutto", ["Reset all", "Restablecer todo", "Alles zurücksetzen", "Tout réinitialiser"]),
    ("Inverti Display", ["Invert display", "Invertir vista", "Anzeige invertieren", "Inverser l'affichage"]),
    ("Impostazioni Livello", ["Layer settings", "Ajustes de capa", "Ebeneneinstellungen", "Paramètres du calque"]),
    ("Impostazioni immagine", ["Image settings", "Ajustes de imagen", "Bildeinstellungen", "Paramètres de l'image"]),
    ("Modalità Immagine:", ["Image mode:", "Modo de imagen:", "Bildmodus:", "Mode image :"]),
    ("Intervallo Linea (mm)", ["Line interval (mm)", "Intervalo de línea (mm)", "Zeilenabstand (mm)", "Intervalle de ligne (mm)"]),
    ("Contrasto:", ["Contrast:", "Contraste:", "Kontrast:", "Contraste :"]),
    ("Luminosità:", ["Brightness:", "Brillo:", "Helligkeit:", "Luminosité :"]),
    ("Gamma:", ["Gamma:", "Gamma:", "Gamma:", "Gamma :"]),
    ("Ottimizza Raggio:", ["Enhance radius:", "Radio de mejora:", "Schärfe-Radius:", "Rayon d'amélioration :"]),
    ("Ottimizza Quantità:", ["Enhance amount:", "Cantidad de mejora:", "Schärfe-Stärke:", "Quantité d'amélioration :"]),
    ("Regolazioni annullate ({})", ["Adjustments cancelled ({})", "Ajustes cancelados ({})", "Anpassungen verworfen ({})", "Réglages annulés ({})"]),
    ("Priorità ordine taglio", ["Cut order priority", "Prioridad de orden de corte", "Schnittreihenfolge-Priorität", "Priorité d'ordre de découpe"]),
    // adjust image zoom
    ("Riduci entrambe le immagini", ["Zoom both images out", "Alejar ambas imágenes", "Beide Bilder verkleinern", "Dézoomer les deux images"]),
    ("Ingrandisci entrambe le immagini", ["Zoom both images in", "Acercar ambas imágenes", "Beide Bilder vergrößern", "Zoomer les deux images"]),
    ("Adatta", ["Fit", "Ajustar", "Einpassen", "Ajuster"]),
    ("Mostra le immagini intere (anche doppio clic)", ["Show the whole images (or double-click)", "Mostrar las imágenes completas (o doble clic)", "Ganze Bilder zeigen (oder Doppelklick)", "Afficher les images entières (ou double-clic)"]),
    ("Rotellina: zoom · trascina: sposta", ["Wheel: zoom · drag: pan", "Rueda: zoom · arrastrar: mover", "Mausrad: Zoom · Ziehen: verschieben", "Molette : zoom · glisser : déplacer"]),
    // image presets
    ("Salva le impostazioni predefinite in un file", ["Save the presets to a file", "Guardar los ajustes predefinidos en un archivo", "Voreinstellungen in eine Datei speichern", "Enregistrer les préréglages dans un fichier"]),
    ("Impostazioni predefinite salvate in {}", ["Presets saved to {}", "Ajustes predefinidos guardados en {}", "Voreinstellungen gespeichert in {}", "Préréglages enregistrés dans {}"]),
    ("Salvataggio non riuscito", ["Saving failed", "Error al guardar", "Speichern fehlgeschlagen", "Échec de l'enregistrement"]),
    ("Carica impostazioni predefinite da un file", ["Load presets from a file", "Cargar ajustes predefinidos de un archivo", "Voreinstellungen aus Datei laden", "Charger des préréglages depuis un fichier"]),
    ("Impostazioni predefinite caricate: {}", ["Presets loaded: {}", "Ajustes predefinidos cargados: {}", "Voreinstellungen geladen: {}", "Préréglages chargés : {}"]),
    ("Il file non contiene impostazioni predefinite", ["The file holds no presets", "El archivo no contiene ajustes predefinidos", "Die Datei enthält keine Voreinstellungen", "Le fichier ne contient aucun préréglage"]),
    ("Elimina l'impostazione predefinita scelta", ["Delete the chosen preset", "Eliminar el ajuste predefinido elegido", "Gewählte Voreinstellung löschen", "Supprimer le préréglage choisi"]),
    ("Salva le impostazioni attuali come predefinite", ["Save the current settings as a preset", "Guardar los ajustes actuales como predefinidos", "Aktuelle Einstellungen als Voreinstellung speichern", "Enregistrer les réglages actuels comme préréglage"]),
    ("Salva come:", ["Save as:", "Guardar como:", "Speichern als:", "Enregistrer sous :"]),
    // image preset groups

    // invert display tip
    ("Mostra l'immagine finale con i colori invertiti, solo sullo schermo: utile per vedere come apparirà su un materiale scuro, dove il laser schiarisce invece di scurire. Non cambia l'incisione.", ["Shows the final image with inverted colours, on screen only: useful to see how it will look on a dark material, where the laser lightens instead of darkening. It doesn't change the engraving.", "Muestra la imagen final con los colores invertidos, solo en pantalla: útil para ver cómo quedará en un material oscuro, donde el láser aclara en lugar de oscurecer. No cambia el grabado.", "Zeigt das fertige Bild mit umgekehrten Farben, nur auf dem Bildschirm: nützlich, um zu sehen, wie es auf dunklem Material aussieht, wo der Laser aufhellt statt abzudunkeln. Die Gravur ändert sich nicht.", "Affiche l'image finale en couleurs inversées, à l'écran seulement : utile pour voir le rendu sur un matériau sombre, où le laser éclaircit au lieu d'assombrir. Ne change pas la gravure."]),
    // built-in image presets
    ("Base", ["Basic", "Básico", "Basis", "Basique"]),
    ("Vernice nera su bianco", ["Black paint on white", "Pintura negra sobre blanco", "Schwarze Farbe auf Weiß", "Peinture noire sur blanc"]),
    // translation audit
    ("Predefinito", ["Default", "Predeterminado", "Standard", "Par défaut"]),
    ("Livello di correzione errori", ["Error correction level", "Nivel de corrección de errores", "Fehlerkorrekturstufe", "Niveau de correction d'erreur"]),
    // trace image window
    ("Taglio esterno", ["Cutoff", "Corte", "Untergrenze", "Seuil bas"]),
    ("Traccia trasparenza", ["Trace transparency", "Trazar transparencia", "Transparenz nachzeichnen", "Tracer la transparence"]),
    ("Traccia della linea centrale", ["Centerline trace", "Trazar línea central", "Mittellinie nachzeichnen", "Tracer la ligne centrale"]),
    ("Traccia schizzo", ["Sketch trace", "Trazar boceto", "Skizze nachzeichnen", "Tracer l'esquisse"]),
    ("Elimina l'immagine dopo la traccia", ["Delete image after trace", "Eliminar la imagen después de trazar", "Bild nach dem Nachzeichnen löschen", "Supprimer l'image après le tracé"]),
    ("Ignora meno di", ["Ignore less than", "Ignorar menos de", "Ignorieren unter", "Ignorer moins de"]),
    ("Le parti più piccole di questi pixel non vengono tracciate", ["Parts smaller than these pixels are not traced", "Las partes menores que estos píxeles no se trazan", "Teile kleiner als diese Pixel werden nicht nachgezeichnet", "Les parties plus petites que ces pixels ne sont pas tracées"]),
    ("Arrotonda i gradini dei pixel", ["Rounds the pixel steps", "Redondea los escalones de los píxeles", "Rundet die Pixelstufen ab", "Arrondit les marches des pixels"]),
    ("Ottimizza", ["Optimize", "Optimizar", "Optimieren", "Optimiser"]),
    ("Toglie i punti che spostano la linea meno di questi pixel", ["Removes points that move the line by less than these pixels", "Quita los puntos que mueven la línea menos de estos píxeles", "Entfernt Punkte, die die Linie um weniger als diese Pixel verschieben", "Retire les points qui déplacent la ligne de moins de ces pixels"]),
    ("Dissolvenza immagine", ["Fade image", "Atenuar imagen", "Bild abblenden", "Estomper l'image"]),
    ("Mostra punti", ["Show points", "Mostrar puntos", "Punkte anzeigen", "Afficher les points"]),
    ("Cancella limite", ["Clear boundary", "Borrar límite", "Begrenzung löschen", "Effacer la limite"]),
    ("Trascina sull'anteprima per tracciare solo una parte", ["Drag on the preview to trace only a part", "Arrastra sobre la vista previa para trazar solo una parte", "Auf der Vorschau ziehen, um nur einen Teil nachzuzeichnen", "Faites glisser sur l'aperçu pour ne tracer qu'une partie"]),
    ("{} x {} · {} linee", ["{} x {} · {} lines", "{} x {} · {} líneas", "{} x {} · {} Linien", "{} x {} · {} lignes"]),
    // proportion key on Windows
    ("Maiusc: rapporto 1:1 · Ctrl: dal centro", ["Shift: 1:1 ratio · Ctrl: from centre", "Mayús: proporción 1:1 · Ctrl: desde el centro", "Umschalt: 1:1 · Strg: von der Mitte", "Maj : rapport 1:1 · Ctrl : depuis le centre"]),
    // rotate arrows
    ("Trascina la freccia per ruotare liberamente intorno al centro", ["Drag the arrow to rotate freely about the centre", "Arrastra la flecha para girar libremente alrededor del centro", "Pfeil ziehen, um frei um die Mitte zu drehen", "Faites glisser la flèche pour tourner librement autour du centre"]),
    // rotate key
    ("Tieni premuto R e trascina una freccia agli angoli per ruotare", ["Hold R and drag an arrow at the corners to rotate", "Mantén R y arrastra una flecha de las esquinas para girar", "R gedrückt halten und einen Eckpfeil ziehen, um zu drehen", "Maintenez R et faites glisser une flèche des coins pour tourner"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_unique_and_placeholders_match() {
        let mut seen = std::collections::HashSet::new();
        for (k, v) in ROWS {
            assert!(seen.insert(*k), "duplicate key {k}");
            let n = k.matches("{}").count();
            for t in v {
                assert_eq!(t.matches("{}").count(), n, "placeholder mismatch in {k} -> {t}");
            }
        }
    }

    /// Every fixed text the program shows through tr()/trf() has its four translations.
    #[test]
    fn every_text_is_translated() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let keys: std::collections::HashSet<&str> = ROWS.iter().map(|(k, _)| *k).collect();
        let mut missing = std::collections::BTreeSet::new();
        let mut checked = 0;
        for f in files {
            let s = std::fs::read_to_string(&f).unwrap();
            for start in ["tr(\"", "trf(\""] {
                let mut rest = s.as_str();
                while let Some(i) = rest.find(start) {
                    // only the functions themselves, not names ending in tr (e.g. attr)
                    let before = rest[..i].chars().last();
                    rest = &rest[i + start.len()..];
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let mut end = 0;
                    let b = rest.as_bytes();
                    while end < b.len() && b[end] != b'"' {
                        end += if b[end] == b'\\' { 2 } else { 1 };
                    }
                    let raw = &rest[..end.min(rest.len())];
                    let text = raw.replace("\\n", "\n").replace("\\\"", "\"");
                    checked += 1;
                    if !keys.contains(text.as_str()) {
                        missing.insert(format!("{}: {}", f.file_name().unwrap().to_string_lossy(), raw));
                    }
                }
            }
        }
        // names kept in lists and translated where they're shown
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for (file, from, to) in [
            ("settings_ui.rs", "const TABS", "\n"),
            ("device_ui.rs", "const TABS", "\n"),
            ("settings_ui.rs", "let sizes =", "// two sliders"),
            ("settings_ui.rs", "let units = [", "for (a, al"),
            ("model.rs", "LASER_SOURCES", "];"),
            ("vartext.rs", "EVAL_TYPES", "];"),
        ] {
            let s = std::fs::read_to_string(src.join(file)).unwrap();
            let Some(i) = s.find(from) else { continue };
            let part = &s[i..];
            let part = &part[..part.find(to).unwrap_or(part.len())];
            for (n, piece) in part.split('"').enumerate() {
                if n % 2 == 1 && piece.chars().any(|c| c.is_alphabetic()) {
                    checked += 1;
                    if !keys.contains(piece) {
                        missing.insert(format!("{file}: {piece}"));
                    }
                }
            }
        }
        assert!(checked > 1000, "only {checked} texts found");
        // every text has its Chinese too, and the Chinese table holds nothing else
        let zh: std::collections::HashSet<&str> = crate::i18n_zh::ZH.iter().map(|(k, _)| *k).collect();
        for k in &keys {
            if !zh.contains(k) {
                missing.insert(format!("zh: {k}"));
            }
        }
        for k in &zh {
            if !keys.contains(k) {
                missing.insert(format!("zh, not in the table: {k}"));
            }
        }
        assert!(missing.is_empty(), "untranslated texts:\n{}", missing.into_iter().collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn lookup_and_fill() {
        set(Lang::De);
        assert_eq!(tr("Salva"), "Speichern");
        assert_eq!(trf("Raggruppati {} oggetti", &[&3]), "3 Objekte gruppiert");
        set(Lang::It);
        assert_eq!(tr("Salva"), "Salva");
        assert_eq!(Lang::from_code("fr-CA"), Some(Lang::Fr));
        // Simplified Chinese, whatever form the system gives its code in
        for c in ["zh-Hans", "zh-Hans-CN", "zh_CN", "zh"] {
            assert_eq!(Lang::from_code(c), Some(Lang::Zh), "{c}");
        }
        set(Lang::Zh);
        assert_eq!(tr("Salva"), "保存");
        assert_eq!(trf("Raggruppati {} oggetti", &[&3]), "已将 3 个对象分组");
        assert_eq!(cancel(), "取消");
        set(Lang::It);
    }
}
