//! Elenco file: the jobs kept in the laser's own memory (the original's LaserFilesWidget with each
//! protocol's GetFileList / UploadLaserFile / ExecuteLaserFile / DeleteLaserFile): list them, send
//! the current job there under a name, run one, delete one.
//!
//! - Ruida (network): the number of files is read at memory address 0x0405; file n's name with
//!   E8 01 n, run with E8 03 n (as Protocol_Ruida::ExecuteLaserFile 0x100ab2f14), deleted with
//!   E8 00 n; a job is stored by sending it after E8 02 E7 01 name 00. Untested on a real
//!   controller.
//! - Marlin (SD card): M20 lists, M23 + M24 run, M30 deletes, M28 / M29 write a file.
//! - GRBL with an SD card: grblHAL ($F lists, $F=name runs, $FD=name deletes) or FluidNC
//!   ($SD/List, $SD/Run=, $SD/Delete=); writing a file isn't possible over the serial line.
//!   Standard GRBL has no file memory.

use crate::app::RayEtch;
use crate::devicetypes::{Kind, kind, ruida_decode, ruida_encode};
use crate::i18n::{tr, trf};
use eframe::egui::{self, RichText};
use std::sync::{Arc, Mutex};

/// Ruida: the memory address holding the number of stored files.
pub const RUIDA_FILE_COUNT_ADDR: [u8; 2] = [0x04, 0x05];
/// Ruida: the wait for each answer, ms.
pub const RUIDA_REPLY_MS: u64 = 1500;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub size: Option<u64>,
    /// Ruida's file number (1-based)
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dialect {
    Marlin,
    GrblHal,
    FluidNc,
}

#[derive(Default)]
pub struct FileList {
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub status: String,
    /// a Ruida request running on a thread: its answer
    pub task: Option<Arc<Mutex<Option<Result<Vec<Entry>, String>>>>>,
    /// a serial listing under way: the lines are being collected
    pub listening: Option<Dialect>,
    marlin_open: bool,
    pub upload_name: String,
}

// ------------------------------------------------------------------ Ruida

fn num14(n: usize) -> [u8; 2] {
    [((n >> 7) & 0x7F) as u8, (n & 0x7F) as u8]
}

/// One command to the controller and its answer (unscrambled), the ack left out.
fn ruida_ask(ip: &str, magic: u8, cmd: &[u8], want: &[u8]) -> Result<Vec<u8>, String> {
    use std::net::UdpSocket;
    let sock = UdpSocket::bind(("0.0.0.0", crate::devicetypes::RUIDA_REPLY_PORT)).or_else(|_| UdpSocket::bind("0.0.0.0:0")).map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(std::time::Duration::from_millis(RUIDA_REPLY_MS))).ok();
    let data: Vec<u8> = cmd.iter().map(|b| ruida_encode(*b, magic)).collect();
    let sum: u32 = data.iter().map(|b| *b as u32).sum();
    let mut pkt = vec![((sum >> 8) & 0xFF) as u8, (sum & 0xFF) as u8];
    pkt.extend_from_slice(&data);
    sock.send_to(&pkt, format!("{ip}:{}", crate::devicetypes::RUIDA_PORT)).map_err(|e| e.to_string())?;
    for _ in 0..4 {
        let mut buf = [0u8; 2048];
        match sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                let d: Vec<u8> = buf[..n].iter().map(|b| ruida_decode(*b, magic)).collect();
                if d.starts_with(want) {
                    return Ok(d);
                }
            }
            Err(_) => break,
        }
    }
    Err(tr("il controller Ruida non risponde").into())
}

fn ruida_list(ip: &str, magic: u8) -> Result<Vec<Entry>, String> {
    let mut q = vec![0xDA, 0x00];
    q.extend_from_slice(&RUIDA_FILE_COUNT_ADDR);
    let mut want = vec![0xDA, 0x01];
    want.extend_from_slice(&RUIDA_FILE_COUNT_ADDR);
    let r = ruida_ask(ip, magic, &q, &want)?;
    let v = r.get(4..9).ok_or_else(|| tr("risposta del controller non valida").to_string())?;
    let count = v.iter().fold(0u64, |a, b| (a << 7) | (*b as u64 & 0x7F)) as usize;
    let mut out = Vec::new();
    for i in 1..=count.min(999) {
        let mut cmd = vec![0xE8, 0x01];
        cmd.extend_from_slice(&num14(i));
        let r = ruida_ask(ip, magic, &cmd, &[0xE8, 0x01])?;
        let name: String = r.iter().skip(4).take_while(|b| **b != 0).map(|b| *b as char).collect();
        out.push(Entry { name: if name.is_empty() { trf("File {}", &[&i.to_string()]) } else { name }, size: None, index: i });
    }
    Ok(out)
}

fn ruida_cmd(ip: &str, magic: u8, op: u8, index: usize) -> Result<(), String> {
    let mut cmd = vec![0xE8, op];
    cmd.extend_from_slice(&num14(index));
    crate::devicetypes::ruida_send(ip, magic, &cmd.iter().map(|b| ruida_encode(*b, magic)).collect::<Vec<_>>())
}

/// A job stored under `name`: the name command then the program, both scrambled.
pub fn ruida_store_bytes(name: &str, program_scrambled: &[u8], magic: u8) -> Vec<u8> {
    let mut head = vec![0xE8, 0x02, 0xE7, 0x01];
    head.extend(name.bytes().filter(|b| b.is_ascii_graphic() || *b == b' ').take(32));
    head.push(0);
    let mut v: Vec<u8> = head.iter().map(|b| ruida_encode(*b, magic)).collect();
    v.extend_from_slice(program_scrambled);
    v
}

// ------------------------------------------------------------------ serial lines

/// One line from the laser while a listing is under way; Some(true) when the listing ended.
pub fn parse_line(d: Dialect, open: &mut bool, line: &str, out: &mut Vec<Entry>) -> bool {
    let t = line.trim();
    match d {
        Dialect::Marlin => {
            if t.eq_ignore_ascii_case("Begin file list") {
                *open = true;
            } else if t.eq_ignore_ascii_case("End file list") {
                return true;
            } else if *open && !t.is_empty() {
                let mut it = t.split_whitespace();
                if let Some(name) = it.next() {
                    let size = it.next().and_then(|s| s.parse().ok());
                    out.push(Entry { name: name.to_string(), size, index: out.len() + 1 });
                }
            }
            false
        }
        Dialect::GrblHal | Dialect::FluidNc => {
            if let Some(rest) = t.strip_prefix("[FILE:") {
                let rest = rest.trim_end_matches(']');
                let mut parts = rest.split('|');
                let name = parts.next().unwrap_or("").trim().to_string();
                let size = parts.find_map(|p| p.strip_prefix("SIZE:")).and_then(|s| s.trim().parse().ok());
                if !name.is_empty() {
                    out.push(Entry { name, size, index: out.len() + 1 });
                }
                false
            } else {
                t == "ok" || t.starts_with("error")
            }
        }
    }
}

impl RayEtch {
    fn file_dialect(&self) -> Option<Dialect> {
        match kind(&self.doc.device) {
            Kind::Marlin => Some(Dialect::Marlin),
            Kind::Grbl | Kind::Custom => {
                let fluid = self.console.iter().rev().take(400).any(|l| l.to_ascii_lowercase().contains("fluidnc"));
                Some(if fluid { Dialect::FluidNc } else { Dialect::GrblHal })
            }
            _ => None,
        }
    }

    /// What the laser can do with files: None when it keeps none.
    pub fn files_supported(&self) -> Option<&'static str> {
        match kind(&self.doc.device) {
            Kind::Ruida => Some(tr("File nella memoria del controller Ruida")),
            Kind::Marlin => Some(tr("File sulla scheda SD della stampante/laser Marlin")),
            Kind::Grbl | Kind::Custom => Some(tr("File sulla scheda SD (grblHAL o FluidNC; GRBL standard non ha memoria per i file)")),
            _ => None,
        }
    }

    pub fn files_refresh(&mut self) {
        self.files.selected = None;
        match kind(&self.doc.device) {
            Kind::Ruida => {
                let ip = self.doc.device.ruida.ip.trim().to_string();
                if ip.is_empty() {
                    self.files.status = tr("Manca l'indirizzo IP del controller Ruida (Impostazioni periferica)").into();
                    return;
                }
                let magic = self.doc.device.ruida.magic;
                let slot = Arc::new(Mutex::new(None));
                self.files.task = Some(slot.clone());
                self.files.status = tr("Lettura dell'elenco dei file…").into();
                std::thread::spawn(move || {
                    let r = ruida_list(&ip, magic);
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(r);
                    }
                });
            }
            _ => {
                let Some(d) = self.file_dialect() else { return };
                if self.connected.is_none() {
                    self.files.status = tr("Nessun laser collegato.").into();
                    return;
                }
                self.files.entries.clear();
                self.files.listening = Some(d);
                self.files.marlin_open = false;
                self.files.status = tr("Lettura dell'elenco dei file…").into();
                let cmd = match d {
                    Dialect::Marlin => "M20",
                    Dialect::GrblHal => "$F",
                    Dialect::FluidNc => "$SD/List",
                };
                self.send_lines(vec![cmd.into()]);
            }
        }
    }

    /// A line from the laser (Ev::Received): collected while listing.
    pub fn files_received(&mut self, line: &str) {
        let Some(d) = self.files.listening else { return };
        let mut open = self.files.marlin_open;
        let done = parse_line(d, &mut open, line, &mut self.files.entries);
        self.files.marlin_open = open;
        if done {
            self.files.listening = None;
            self.files.status = trf("{} file", &[&self.files.entries.len().to_string()]);
        }
    }

    /// Each frame: the Ruida answer, when it is in.
    pub fn files_tick(&mut self) {
        let Some(t) = &self.files.task else { return };
        let got = t.lock().ok().and_then(|mut s| s.take());
        if let Some(r) = got {
            self.files.task = None;
            match r {
                Ok(v) => {
                    self.files.status = trf("{} file", &[&v.len().to_string()]);
                    self.files.entries = v;
                }
                Err(e) => self.files.status = e,
            }
        }
    }

    pub fn files_run(&mut self) {
        let Some(e) = self.files.selected.and_then(|i| self.files.entries.get(i)).cloned() else { return };
        match kind(&self.doc.device) {
            Kind::Ruida => {
                let (ip, magic) = (self.doc.device.ruida.ip.trim().to_string(), self.doc.device.ruida.magic);
                self.files.status = match ruida_cmd(&ip, magic, 0x03, e.index) {
                    Ok(()) => trf("Avviato «{}»", &[&e.name]),
                    Err(err) => err,
                };
            }
            _ => {
                let lines = match self.file_dialect() {
                    Some(Dialect::Marlin) => vec![format!("M23 {}", e.name), "M24".into()],
                    Some(Dialect::GrblHal) => vec![format!("$F={}", e.name)],
                    Some(Dialect::FluidNc) => vec![format!("$SD/Run={}", e.name)],
                    None => return,
                };
                self.send_lines(lines);
                self.files.status = trf("Avviato «{}»", &[&e.name]);
            }
        }
    }

    pub fn files_delete(&mut self) {
        let Some(e) = self.files.selected.and_then(|i| self.files.entries.get(i)).cloned() else { return };
        match kind(&self.doc.device) {
            Kind::Ruida => {
                let (ip, magic) = (self.doc.device.ruida.ip.trim().to_string(), self.doc.device.ruida.magic);
                match ruida_cmd(&ip, magic, 0x00, e.index) {
                    Ok(()) => self.files_refresh(),
                    Err(err) => self.files.status = err,
                }
            }
            _ => {
                let lines = match self.file_dialect() {
                    Some(Dialect::Marlin) => vec![format!("M30 {}", e.name)],
                    Some(Dialect::GrblHal) => vec![format!("$FD={}", e.name)],
                    Some(Dialect::FluidNc) => vec![format!("$SD/Delete={}", e.name)],
                    None => return,
                };
                self.send_lines(lines);
                self.files_refresh();
            }
        }
    }

    /// Carica: the current job into the laser's memory under the name typed.
    pub fn files_upload(&mut self) {
        let name = self.files.upload_name.trim().to_string();
        if name.is_empty() {
            self.files.status = tr("Scrivi un nome per il file").into();
            return;
        }
        let (job, g) = self.job_gcode();
        if job.moves.is_empty() {
            self.files.status = tr("Niente da emettere: aggiungi forme su un livello con Emissione attiva.").into();
            return;
        }
        match kind(&self.doc.device) {
            Kind::Ruida => {
                let ip = self.doc.device.ruida.ip.trim().to_string();
                let magic = self.doc.device.ruida.magic;
                let data = ruida_store_bytes(&name, &crate::devicetypes::ruida_file(&self.doc, &job, &self.output_opts()), magic);
                self.files.status = tr("Invio in corso…").into();
                let slot = Arc::new(Mutex::new(None));
                self.files.task = Some(slot.clone());
                std::thread::spawn(move || {
                    let r = crate::devicetypes::ruida_send(&ip, magic, &data).and_then(|_| ruida_list(&ip, magic));
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(r);
                    }
                });
            }
            Kind::Marlin => {
                let mut lines = vec![format!("M28 {name}")];
                lines.extend(g.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with(';')));
                lines.push("M29".into());
                self.send_lines(lines);
                self.files.status = trf("«{}» scritto sulla scheda SD", &[&name]);
            }
            _ => self.files.status = tr("Questo controller non accetta file dalla linea seriale: copia il file .gcode sulla scheda SD").into(),
        }
    }
}

pub fn panel(app: &mut RayEtch, ui: &mut egui::Ui) {
    app.files_tick();
    let dim = crate::theme::p().text_dim;
    let Some(what) = app.files_supported() else {
        ui.label(RichText::new(tr("Questo tipo di laser non conserva file nella sua memoria.")).color(dim));
        return;
    };
    ui.label(RichText::new(what).color(dim));
    ui.add_space(4.0);
    let busy = app.files.task.is_some() || app.files.listening.is_some();
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(!busy, egui::Button::new(tr("Aggiorna"))).clicked() {
            app.files_refresh();
        }
        let sel = app.files.selected.is_some();
        if ui.add_enabled(!busy && sel, egui::Button::new(tr("Avvia"))).clicked() {
            app.files_run();
        }
        if ui.add_enabled(!busy && sel, egui::Button::new(tr("Elimina"))).clicked() {
            app.files_delete();
        }
        if busy {
            ui.spinner();
        }
    });
    ui.add_space(4.0);
    egui::Frame::new().fill(crate::theme::p().field).corner_radius(4).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(120.0);
        if app.files.entries.is_empty() {
            ui.label(RichText::new(tr("Nessun file. Premi Aggiorna per leggere l'elenco.")).color(dim));
        }
        let entries = app.files.entries.clone();
        for (i, e) in entries.iter().enumerate() {
            let label = match e.size {
                Some(s) => format!("{}    {}", e.name, human_size(s)),
                None => e.name.clone(),
            };
            let r = ui.selectable_label(app.files.selected == Some(i), label);
            if r.clicked() {
                app.files.selected = Some(i);
            }
            if r.double_clicked() {
                app.files.selected = Some(i);
                app.files_run();
            }
        }
    });
    ui.add_space(6.0);
    ui.label(RichText::new(tr("Invia il lavoro attuale alla memoria del laser")).strong());
    ui.horizontal(|ui| {
        ui.label(tr("Nome"));
        ui.add(egui::TextEdit::singleline(&mut app.files.upload_name).desired_width(140.0).hint_text("LAVORO.GC"));
        if ui.add_enabled(!busy, egui::Button::new(tr("Carica"))).clicked() {
            app.files_upload();
        }
    });
    if !app.files.status.is_empty() {
        ui.label(RichText::new(app.files.status.clone()).color(dim));
    }
}

fn human_size(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / (1u64 << 20) as f64)
    } else if b >= 1024 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listings_are_read() {
        let mut v = Vec::new();
        let mut open = false;
        for l in ["echo:SD card ok", "Begin file list", "JOB1.GCO 1234", "LOGO.GCO 99", "End file list"] {
            if parse_line(Dialect::Marlin, &mut open, l, &mut v) {
                break;
            }
        }
        assert_eq!(v.iter().map(|e| (e.name.as_str(), e.size)).collect::<Vec<_>>(), vec![("JOB1.GCO", Some(1234)), ("LOGO.GCO", Some(99))]);
        let mut w = Vec::new();
        assert!(!parse_line(Dialect::GrblHal, &mut open, "[FILE:/sign.nc|SIZE:5120]", &mut w));
        assert!(parse_line(Dialect::GrblHal, &mut open, "ok", &mut w));
        assert_eq!(w[0].name, "/sign.nc");
        assert_eq!(w[0].size, Some(5120));
        assert_eq!(num14(300), [2, 44]);
        let b = ruida_store_bytes("A", &[], 0x88);
        assert_eq!(b.len(), 6);
        assert_eq!(ruida_decode(b[4], 0x88), b'A');
    }
}
