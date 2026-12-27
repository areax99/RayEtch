//! GRBL serial connection in a background thread: buffered streaming (character counting),
//! realtime commands, and status polling.

use crate::i18n::{tr, trf};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub enum Cmd {
    Connect(String, u32),
    Disconnect,
    /// Queue lines to send (job, jog, console)
    Lines(Vec<String>, bool),
    /// Single realtime byte: '?', '!', '~', 0x18
    Realtime(u8),
    StopJob,
    /// How the controller is talked to (set before connecting)
    Protocol(Proto),
}

/// GRBL streams buffered with realtime commands; Marlin and a ping-pong custom G-code take one
/// line at a time and have no realtime bytes (Protocol_Marlin, the person 25 December 2026).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proto {
    Grbl,
    /// one line, wait for "ok"; position with M114; the end waits for M400
    Marlin,
    /// one line, wait for "ok"; nothing else assumed
    PingPong,
}

/// Marlin's position query, and how often it is asked while connected.
pub const MARLIN_POS_CMD: &str = "M114";
pub const MARLIN_POS_EVERY_MS: u64 = 1000;

/// "X:10.00 Y:20.00 Z:0.00 E:0.00 Count X:…" → (x, y, z).
pub fn parse_m114(line: &str) -> Option<([f64; 2], Option<f64>)> {
    let head = line.split("Count").next()?;
    let get = |k: &str| head.split_whitespace().find_map(|t| t.strip_prefix(k)).and_then(|v| v.parse::<f64>().ok());
    Some(([get("X:")?, get("Y:")?], get("Z:")))
}

pub enum Ev {
    Connected(String),
    Disconnected(String),
    Received(String),
    Sent(String),
    Progress(usize, usize),
    /// The job has run to the end and the head has stopped (GRBL back to Idle); the number of
    /// lines GRBL refused with an error along the way
    JobDone(usize),
    /// The job was cut short by the laser (alarm, restart): why, for the person
    JobFailed(String),
    /// `pos`: the machine position (MPos); `work`: the work position (WPos). GRBL reports one of
    /// them; the other comes from the last work offset (WCO) it sent.
    /// `z`: the work Z height, when the controller reports three axes.
    Status { state: String, pos: Option<[f64; 2]>, work: Option<[f64; 2]>, z: Option<f64> },
    /// A port that could not be opened for a reason the person can fix (permission, busy)
    PortProblem(String),
    /// Linux: the system refused the port for lack of permission (the app offers to fix it)
    PortDenied(String),
}

pub struct Laser {
    tx: Sender<Cmd>,
    rx: Receiver<Ev>,
}

impl Laser {
    pub fn new(ctx: eframe::egui::Context) -> Self {
        let (tx, crx) = channel::<Cmd>();
        let (etx, rx) = channel::<Ev>();
        std::thread::spawn(move || worker(crx, etx, ctx));
        Laser { tx, rx }
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
    pub fn poll(&self) -> Vec<Ev> {
        self.rx.try_iter().collect()
    }
}

/// Stop: the longest wait for the feed hold to bring the head to a halt ("Hold:0") before the
/// reset (estimated; a fast head with low acceleration needs more than a fixed 300 ms).
pub const STOP_HOLD_MAX_MS: u64 = 3000;
/// Stop: the longest wait for GRBL to restart after the reset (ESP32 boards take a few seconds).
pub const RESET_WAIT_MS: u64 = 4000;

/// Bytes GRBL's serial receive buffer holds (GRBL 1.1: 128; one kept free). The original streams
/// a job "buffered" (TransferMode, TargetBufferSize in Protocol_GCode_Base::CacheSettings
/// 0x1005e9908): lines go out while the ones not yet answered with "ok" fit in the board's buffer.
/// Sending one line and waiting for its "ok" left the planner empty on short raster segments: the
/// head slowed and sped up and the burn came out in darker and lighter stripes (the person,
/// 12 December 2026).
pub const RX_BUFFER: usize = 127;
/// After opening a port, how long to wait for the answers to the wake-up line (estimated).
pub const CONNECT_SETTLE_MS: u64 = 250;

/// The end of a job waits for GRBL to report Idle (the original's WaitForIdleStatus 0x100606424):
/// an "ok" only means a line is in the planner, and the head can still have seconds of moves
/// queued. Status is asked this often meanwhile, and an Idle counts only after this long (so a
/// report asked before the last line was planned isn't taken for the end).
pub const DRAIN_POLL_MS: u64 = 150;
pub const DRAIN_MIN_MS: u64 = 250;
/// Moves GRBL keeps in its planner beyond the line it runs (GRBL 1.1 BLOCK_BUFFER_SIZE 16, one
/// kept free), when the controller doesn't report "Bf:" in its status.
pub const PLANNER_BLOCKS: usize = 15;
/// The job's progress is sent to the window at most this often.
pub const PROGRESS_EVERY_MS: u64 = 200;

/// Lines of the job the head has really done: those GRBL has taken (answered "ok") less those
/// still waiting in its planner. Counting lines sent put the remaining time ahead of the head
/// by as much as the planner holds, minutes on a slow cut (the person, 25 December 2026).
pub fn lines_done(acked: usize, planner_free: Option<usize>, planner_total: usize) -> usize {
    let queued = match planner_free {
        Some(f) => planner_total.saturating_sub(f),
        None => planner_total,
    };
    acked.saturating_sub(queued)
}

/// No answer at all (not even to "?") for this long: the console says the laser isn't answering.
pub const SILENT_WARN_SECS: u64 = 5;
/// The longest a write to the port may keep retrying (a full USB buffer) before the link is lost.
pub const WRITE_RETRY_MS: u64 = 2000;

/// A line sent and not yet answered.
pub struct Sent {
    /// bytes in GRBL's buffer (newline included)
    pub bytes: usize,
    /// a "$" system command
    pub sys: bool,
    /// its number in the job (1-based), 0 outside a job
    pub n: usize,
    pub text: String,
}

/// Whether `line` can go out now, given the lines sent and not yet answered. A "$" system command
/// (settings, unlock, homing) goes alone: GRBL writes settings to EEPROM and must not receive more
/// meanwhile.
pub fn can_send(line: &str, in_flight: &VecDeque<Sent>, buffer: usize) -> bool {
    if in_flight.is_empty() {
        return true;
    }
    if line.starts_with('$') || in_flight.iter().any(|s| s.sys) {
        return false;
    }
    let used: usize = in_flight.iter().map(|s| s.bytes).sum();
    used + line.len() + 1 <= buffer
}

/// Errors that aren't a fault (Protocol_GRBL::ErrorIsOK 0x10062bea0): error:15, a jog past the
/// machine's travel, which GRBL simply ignores.
pub fn error_is_ok(line: &str) -> bool {
    line.starts_with("error:15")
}

/// What a GRBL 1.1 error code means (the original keeps its own list, ParseErrorCode 0x100609a00).
pub fn error_text(code: u32) -> &'static str {
    match code {
        1 => tr("comando non riconosciuto (manca la lettera)"),
        2 => tr("numero mancante o non valido"),
        3 => tr("comando $ non riconosciuto"),
        8 => tr("comando non accettato mentre il laser non è fermo"),
        9 => tr("comandi bloccati: il laser è in allarme o va sbloccato ($X)"),
        10 => tr("limiti software attivi ma senza Home"),
        11 => tr("riga troppo lunga"),
        13 => tr("sportello aperto"),
        15 => tr("movimento oltre l'area di lavoro, ignorato"),
        20 => tr("comando G-code non supportato"),
        22 => tr("velocità (F) non impostata"),
        24 | 25 => tr("comando G-code in conflitto sulla stessa riga"),
        33 => tr("destinazione non valida"),
        _ => tr("errore del G-code"),
    }
}

/// What a GRBL 1.1 alarm code means.
pub fn alarm_text(code: u32) -> &'static str {
    match code {
        1 => tr("finecorsa toccato: posizione persa, serve Home"),
        2 => tr("il lavoro esce dall'area di lavoro (limiti software)"),
        3 => tr("reset durante un movimento: posizione persa, serve Home o $X"),
        4 | 5 => tr("sonda non riuscita"),
        6..=9 => tr("Home non riuscito: controlla i finecorsa"),
        10 => tr("finecorsa attivo all'avvio"),
        _ => tr("allarme del laser"),
    }
}

fn code_of(line: &str) -> Option<u32> {
    line.split(':').nth(1).and_then(|c| c.trim().parse().ok())
}

/// Write all of `bytes`, retrying while the port is momentarily full (a write can time out on a
/// slow USB adapter, which used to drop the link or lose a realtime byte).
fn write_retry(p: &mut Box<dyn serialport::SerialPort>, mut bytes: &[u8]) -> std::io::Result<()> {
    let end = Instant::now() + Duration::from_millis(WRITE_RETRY_MS);
    while !bytes.is_empty() {
        match p.write(bytes) {
            Ok(0) => {}
            Ok(n) => bytes = &bytes[n..],
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted) => {}
            Err(e) => return Err(e),
        }
        if !bytes.is_empty() && Instant::now() > end {
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "write"));
        }
    }
    Ok(())
}

/// How often the background list of serial ports is refreshed.
pub const PORT_SCAN_EVERY: Duration = Duration::from_secs(2);

/// The serial ports, and which of them are USB, as last read by the background scanner.
#[derive(Default, Clone)]
struct PortList {
    all: Vec<String>,
    usb: Vec<String>,
    /// at least one scan has finished
    ready: bool,
}

/// The serial ports are listed on a thread of their own, every PORT_SCAN_EVERY, and the window
/// only reads the last list. On Windows asking the system for its ports (SetupAPI, Bluetooth
/// included) can take hundreds of milliseconds, and the window used to ask twice every 3 s
/// while looking for the laser: the person's PC froze on Windows and ran smoothly on Linux.
fn port_list() -> &'static std::sync::Mutex<PortList> {
    static LIST: std::sync::OnceLock<std::sync::Mutex<PortList>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        std::thread::spawn(|| loop {
            let ports = serialport::available_ports().unwrap_or_default();
            let all = ports.iter().map(|p| p.port_name.clone()).collect();
            let usb = ports.iter().filter(|p| matches!(p.port_type, serialport::SerialPortType::UsbPort(_))).map(|p| p.port_name.clone()).collect();
            if let Ok(mut l) = port_list().lock() {
                *l = PortList { all, usb, ready: true };
            }
            std::thread::sleep(PORT_SCAN_EVERY);
        });
        std::sync::Mutex::new(PortList::default())
    })
}

/// The serial ports (from the background scan; empty until the first scan is done).
pub fn list_ports() -> Vec<String> {
    port_list().lock().map(|l| l.all.clone()).unwrap_or_default()
}

/// Whether the first background scan of the ports has finished.
pub fn ports_ready() -> bool {
    port_list().lock().map(|l| l.ready).unwrap_or(false)
}

/// The udev rule that opens USB serial ports to the person at the computer (Linux).
pub const LINUX_UDEV_RULE: &str = include_str!("../packaging/linux/70-rayetch-laser.rules");
/// Where the rule goes.
pub const LINUX_UDEV_PATH: &str = "/etc/udev/rules.d/70-rayetch-laser.rules";

/// Linux: give this user access to USB serial lasers and Galvo boards without the dialout group
/// or logging out.
/// The system's own password window (pkexec) asks once; then the udev rule is installed, udev
/// re-reads its rules and re-applies them to the lasers already plugged in, and `port`
/// (the serial port or USB node that was refused) is opened up right away too. Blocks until the person answers.
pub fn linux_grant_access(port: &str) -> Result<(), String> {
    let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let rule = LINUX_UDEV_RULE.replace('\'', "");
    let script = format!(
        "printf '%s' {rule} > {path} && chmod 644 {path} && \
         (udevadm control --reload-rules || true) && \
         (udevadm trigger --subsystem-match=tty --action=add || true) && \
         (udevadm trigger --subsystem-match=usb --attr-match=idVendor=9588 --action=add || true) && \
         (udevadm settle --timeout=5 || true) && \
         ([ ! -e {port} ] || chmod a+rw {port})",
        rule = q(&rule),
        path = q(LINUX_UDEV_PATH),
        port = q(port),
    );
    let out = std::process::Command::new("pkexec").args(["sh", "-c", &script]).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { tr("pkexec non è installato: serve per chiedere la password").to_string() } else { e.to_string() }
    })?;
    if out.status.success() {
        Ok(())
    } else {
        // 126: the password window was closed; 127: not authorised
        let code = out.status.code().unwrap_or(-1);
        if code == 126 || code == 127 {
            Err(tr("Password non inserita: l'accesso non è stato concesso").into())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

/// The ports the system says are USB devices, whatever their name (a laser board on USB).
pub fn usb_ports() -> Vec<String> {
    port_list().lock().map(|l| l.usb.clone()).unwrap_or_default()
}

fn worker(rx: Receiver<Cmd>, tx: Sender<Ev>, ctx: eframe::egui::Context) {
    let mut port: Option<Box<dyn serialport::SerialPort>> = None;
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut job_total = 0usize;
    let mut job_sent = 0usize;
    let mut in_job = false;
    // the lines sent and not yet answered
    let mut in_flight: VecDeque<Sent> = VecDeque::new();
    // lines of this job GRBL refused
    let mut job_errors = 0usize;
    // the job's last line GRBL took, its planner's free blocks (from "Bf:") and their number
    let mut job_acked = 0usize;
    let mut planner_free: Option<usize> = None;
    let mut planner_total = PLANNER_BLOCKS;
    let mut last_progress = Instant::now();
    let mut progress_shown = usize::MAX;
    // every line of the job answered: waiting for GRBL to report Idle (since when)
    let mut draining: Option<Instant> = None;
    // the last time anything came from the port, whether anything ever did, and whether the
    // person has been told it went quiet
    let mut last_rx = Instant::now();
    let mut heard = false;
    let mut silent_warned = false;
    let mut rx_buffer = RX_BUFFER;
    let mut buf = String::new();
    // the work coordinate offset GRBL last reported (WCO), to turn MPos into WPos and back
    let mut wco: [f64; 2] = [0.0, 0.0];
    let mut last_status = Instant::now();
    // GRBL is locked (alarm): the next job unlocks it first
    let mut alarm = false;
    // the last status passed on to the window, so an unchanged one isn't sent again
    let mut last_report: Option<(String, Option<[f64; 2]>, Option<[f64; 2]>, Option<f64>)> = None;
    let mut wco_z = 0.0f64;
    let mut proto = Proto::Grbl;
    // Marlin / ping-pong: Pausa stops sending lines (there is no feed hold)
    let mut soft_paused = false;
    // Marlin: the job's last line is answered and M400 (wait for the moves) has been queued
    let mut m400_sent = false;
    // after a stop's reset, nothing is sent until GRBL greets or this time passes
    let mut resetting_until: Option<Instant> = None;
    let emit = |ev: Ev, tx: &Sender<Ev>| {
        let _ = tx.send(ev);
        ctx.request_repaint();
    };
    loop {
        // commands
        // with a port open the read below already waits (up to 5 ms) for the laser's answers, so
        // commands are only checked here: no extra pause between the lines of a job
        let timeout = if port.is_some() { Duration::ZERO } else { Duration::from_millis(100) };
        match rx.recv_timeout(timeout) {
            Ok(cmd) => match cmd {
                Cmd::Connect(name, baud) => {
                    // a new port: its first status always reaches the window (it confirms the laser)
                    last_report = None;
                    port = None;
                    // DTR and RTS on, as macOS and Linux do when a port opens: on Windows the
                    // serial library leaves both off, and many laser boards (CH340 Arduinos, USB
                    // CDC boards) then never answer, so the laser was not found there
                    match serialport::new(&name, baud).timeout(Duration::from_millis(5)).dtr_on_open(true).open() {
                        Ok(mut p) => {
                            let _ = p.write_request_to_send(true);
                            // a blank line wakes boards that don't restart on opening; the status
                            // queries below then get an answer
                            let _ = p.write_all(b"\r\n");
                            port = Some(p);
                            queue.clear();
                            in_flight.clear();
                            buf.clear();
                            in_job = false;
                            draining = None;
                            last_rx = Instant::now();
                            heard = false;
                            silent_warned = false;
                            // GRBL answers the blank line with "ok"s of its own: nothing goes out
                            // until they are in, so they aren't counted against a sent line
                            resetting_until = Some(Instant::now() + Duration::from_millis(CONNECT_SETTLE_MS));
                            soft_paused = false;
                            if proto == Proto::Marlin {
                                queue.push_back("M115".into());
                            }
                            emit(Ev::Connected(name), &tx);
                        }
                        Err(e) => {
                            // a port the system won't open (no permission, or another program has
                            // it) is said plainly instead of passed over in silence
                            let low = e.to_string().to_lowercase();
                            let hint = if low.contains("permission") || low.contains("access is denied") || low.contains("accesso negato") {
                                if cfg!(windows) {
                                    Some(trf("La porta {} è occupata: chiudi gli altri programmi che usano il laser (LightBurn, LaserGRBL…).", &[&name]))
                                } else {
                                    // Linux and other Unix: the app offers to open the port up
                                    emit(Ev::PortDenied(name.clone()), &tx);
                                    continue;
                                }
                            } else if low.contains("busy") || low.contains("in use") {
                                Some(trf("La porta {} è occupata: chiudi gli altri programmi che usano il laser (LightBurn, LaserGRBL…).", &[&name]))
                            } else {
                                None
                            };
                            match hint {
                                Some(h) => emit(Ev::PortProblem(h), &tx),
                                None => emit(Ev::Disconnected(trf("Impossibile aprire {}: {}", &[&name, &e])), &tx),
                            }
                        }
                    }
                }
                Cmd::Disconnect => {
                    port = None;
                    queue.clear();
                    in_flight.clear();
                    in_job = false;
                    draining = None;
                    emit(Ev::Disconnected(tr("Scollegato").into()), &tx);
                }
                Cmd::Lines(lines, is_job) => {
                    if port.is_none() {
                        emit(Ev::Received(tr("Nessun laser collegato.").into()), &tx);
                    } else {
                        if is_job {
                            in_job = true;
                            job_total = lines.len();
                            job_sent = 0;
                            job_errors = 0;
                            job_acked = 0;
                            progress_shown = usize::MAX;
                            draining = None;
                            // a job started while GRBL is locked in an alarm unlocks it first ($X),
                            // instead of every line being refused with error:9
                            if alarm {
                                queue.push_back("$X".into());
                                alarm = false;
                            }
                        }
                        queue.extend(lines.into_iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with(';')));
                        if is_job {
                            job_total = queue.len();
                        }
                    }
                }
                Cmd::Protocol(pr) => proto = pr,
                Cmd::Realtime(b) if proto != Proto::Grbl => match b {
                    b'!' => soft_paused = true,
                    b'~' => soft_paused = false,
                    _ => {}
                },
                Cmd::Realtime(b) => {
                    if let Some(p) = port.as_mut() {
                        let _ = write_retry(p, &[b]);
                    }
                }
                Cmd::StopJob if proto != Proto::Grbl => {
                    queue.clear();
                    in_job = false;
                    draining = None;
                    soft_paused = false;
                    in_flight.clear();
                    if let Some(p) = port.as_mut() {
                        // Marlin: M410 drops the moves already planned; then the beam off
                        let stop: &[u8] = if proto == Proto::Marlin { b"M410\nM5\n" } else { b"M5\n" };
                        let _ = write_retry(p, stop);
                    }
                    emit(Ev::JobFailed(tr("Lavoro fermato.").into()), &tx);
                }
                Cmd::StopJob => {
                    queue.clear();
                    in_job = false;
                    draining = None;
                    in_flight.clear();
                    if let Some(p) = port.as_mut() {
                        // GRBL's safe stop: a feed hold first, so the head slows to a halt and
                        // keeps its position, then the reset. A reset while moving puts GRBL in
                        // ALARM 3 and it refuses every command until $X or $H (the person had
                        // to press Home and Origine before Avvia worked again). The reset waits
                        // until GRBL says the hold is complete (Hold:0) or it is idle, not a
                        // fixed time: a fast head can need longer to slow down
                        let _ = write_retry(p, b"!");
                        let end = Instant::now() + Duration::from_millis(STOP_HOLD_MAX_MS);
                        let mut seen = String::new();
                        let mut chunk = [0u8; 256];
                        while Instant::now() < end {
                            let _ = write_retry(p, b"?");
                            let t = Instant::now() + Duration::from_millis(50);
                            while Instant::now() < t {
                                if let Ok(n) = p.read(&mut chunk) {
                                    seen.push_str(&String::from_utf8_lossy(&chunk[..n]));
                                }
                            }
                            if seen.contains("<Hold:0") || seen.contains("<Idle") || seen.contains("<Alarm") {
                                break;
                            }
                            // keep only the tail, so a long wait doesn't grow the text
                            if seen.len() > 512 {
                                let cut = seen.len() - 128;
                                seen = seen.get(cut..).unwrap_or("").to_string();
                            }
                        }
                        let _ = write_retry(p, &[crate::gcode::ABORT_BYTE]);
                        // nothing more is sent until GRBL has restarted and greeted
                        resetting_until = Some(Instant::now() + Duration::from_millis(RESET_WAIT_MS));
                        buf.clear();
                    }
                    emit(Ev::JobFailed(tr("Lavoro fermato.").into()), &tx);
                }
            },
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        let Some(p) = port.as_mut() else { continue };
        // read
        let mut chunk = [0u8; 512];
        match p.read(&mut chunk) {
            Ok(n) if n > 0 => {
                last_rx = Instant::now();
                heard = true;
                silent_warned = false;
                buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
                while let Some(i) = buf.find('\n') {
                    let line = buf[..i].trim().to_string();
                    buf.drain(..=i);
                    if line.is_empty() {
                        continue;
                    }
                    // Marlin's position report (M114)
                    if proto == Proto::Marlin && line.starts_with("X:") {
                        if let Some((pos, z)) = parse_m114(&line) {
                            let state = if in_job { if soft_paused { "Hold" } else { "Run" } } else { "Idle" }.to_string();
                            let now = (state.clone(), Some(pos), Some(pos), z);
                            if last_report.as_ref() != Some(&now) {
                                last_report = Some(now);
                                emit(Ev::Status { state, pos: Some(pos), work: Some(pos), z }, &tx);
                            }
                        }
                        continue;
                    }
                    // Marlin's "busy: processing", temperatures and echoes are not answers
                    if proto != Proto::Grbl && (line.starts_with("echo:busy") || line.starts_with("busy:")) {
                        continue;
                    }
                    if line.starts_with('<') {
                        let inner = line.trim_matches(|c| c == '<' || c == '>');
                        let mut parts = inner.split('|');
                        let state = parts.next().unwrap_or("").to_string();
                        let (mut mpos, mut wpos) = (None, None);
                        let (mut mz, mut wz) = (None, None);
                        let third = |v: &str| -> Option<f64> { v.split(',').nth(2).and_then(|x| x.trim().parse().ok()) };
                        let xy = |v: &str| -> Option<[f64; 2]> {
                            let n: Vec<f64> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                            (n.len() >= 2).then(|| [n[0], n[1]])
                        };
                        for part in parts {
                            if let Some(v) = part.strip_prefix("MPos:") {
                                mpos = xy(v);
                                mz = third(v);
                            } else if let Some(v) = part.strip_prefix("WPos:") {
                                wpos = xy(v);
                                wz = third(v);
                            } else if let Some(v) = part.strip_prefix("Bf:") {
                                if let Some(f) = v.split(',').next().and_then(|x| x.trim().parse::<usize>().ok()) {
                                    planner_free = Some(f);
                                    // at rest every block is free: that is the planner's size
                                    if !in_job && in_flight.is_empty() && f > 0 {
                                        planner_total = f;
                                    }
                                }
                                // "Bf:planner,rx": the free receive bytes; with nothing in flight
                                // that is the whole buffer (bigger on grblHAL and ESP32 boards)
                                if let Some(free) = v.split(',').nth(1).and_then(|x| x.trim().parse::<usize>().ok()) {
                                    if in_flight.is_empty() && free > RX_BUFFER + 1 {
                                        rx_buffer = free - 1;
                                    }
                                }
                            } else if let Some(v) = part.strip_prefix("WCO:") {
                                if let Some(o) = xy(v) {
                                    wco = o;
                                }
                                if let Some(z) = third(v) {
                                    wco_z = z;
                                }
                            }
                        }
                        let pos = mpos.or(wpos.map(|w| [w[0] + wco[0], w[1] + wco[1]]));
                        let work = wpos.or(mpos.map(|m| [m[0] - wco[0], m[1] - wco[1]]));
                        let z = wz.or(mz.map(|m| m - wco_z));
                        // the machine says whether it is locked
                        if state.starts_with("Alarm") {
                            alarm = true;
                        } else if state.starts_with("Idle") || state.starts_with("Run") {
                            alarm = false;
                        }
                        // only a change is passed on: an idle laser answering "?" every 300 ms made
                        // the window redraw several times a second for nothing (slow on old PCs)
                        // the end of a job: every line answered and the head stopped
                        if in_job && draining.is_some_and(|t| t.elapsed() >= Duration::from_millis(DRAIN_MIN_MS)) && state.starts_with("Idle") {
                            in_job = false;
                            draining = None;
                            emit(Ev::JobDone(job_errors), &tx);
                        }
                        let now = (state.clone(), pos, work, z);
                        if last_report.as_ref() != Some(&now) {
                            last_report = Some(now);
                            emit(Ev::Status { state, pos, work, z }, &tx);
                        }
                        continue;
                    }
                    // GRBL greeted after a reset: it takes commands again
                    if line.starts_with("Grbl") || line.starts_with("GrblHAL") {
                        // a restart nobody asked for during a job (power dip, USB glitch): the
                        // board has forgotten the lines it had, so the rest can't go on
                        if in_job && resetting_until.is_none() {
                            queue.clear();
                            in_job = false;
                            draining = None;
                            emit(Ev::JobFailed(tr("Il laser si è riavviato durante il lavoro: lavoro interrotto. Controlla alimentazione e cavo USB.").into()), &tx);
                        }
                        resetting_until = None;
                        in_flight.clear();
                        rx_buffer = RX_BUFFER;
                    }
                    // locked: an alarm, or the hint GRBL gives at start when it needs unlocking
                    if line.starts_with("ALARM") || line.contains("'$X' to unlock") || line.contains("$X to unlock") {
                        alarm = true;
                    }
                    // Marlin answers "ok" (sometimes with more after it) and "Error:…"
                    let is_ok = line == "ok" || (proto != Proto::Grbl && line.starts_with("ok"));
                    let is_err = line.starts_with("error") || (proto != Proto::Grbl && line.starts_with("Error"));
                    let answered = if is_ok || is_err { in_flight.pop_front() } else { None };
                    // the M114 asked by the worker itself is not shown
                    if answered.as_ref().is_some_and(|s| s.n == 0 && s.text == MARLIN_POS_CMD) && is_ok {
                        continue;
                    }
                    if let Some(s) = &answered {
                        if in_job && s.n > 0 {
                            job_acked = s.n;
                        }
                    }
                    if is_err {
                        // said with what it means and the line it answers ("On or near line %1:"
                        // in the original's CheckIncomingStreamResults 0x100609078)
                        let what = code_of(&line).map(error_text).unwrap_or("");
                        let mut msg = if what.is_empty() { line.clone() } else { format!("{line} ({what})") };
                        if let Some(s) = &answered {
                            if s.n > 0 {
                                msg = trf("{} — riga {}: {}", &[&msg, &s.n, &s.text]);
                            } else {
                                msg = trf("{} — {}", &[&msg, &s.text]);
                            }
                        }
                        if in_job && !error_is_ok(&line) {
                            job_errors += 1;
                        }
                        emit(Ev::Received(msg), &tx);
                        continue;
                    }
                    if line.starts_with("ALARM") {
                        let what = code_of(&line).map(alarm_text).unwrap_or("");
                        let msg = if what.is_empty() { line.clone() } else { format!("{line} ({what})") };
                        queue.clear();
                        in_flight.clear();
                        if in_job {
                            in_job = false;
                            draining = None;
                            emit(Ev::Received(msg.clone()), &tx);
                            emit(Ev::JobFailed(trf("Lavoro interrotto dal laser: {}", &[&msg])), &tx);
                        } else {
                            emit(Ev::Received(msg), &tx);
                        }
                        continue;
                    }
                    if !is_ok || !in_job {
                        emit(Ev::Received(line), &tx);
                    }
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(e) => {
                port = None;
                emit(Ev::Disconnected(trf("Collegamento perso: {}", &[&e])), &tx);
                continue;
            }
        }
        // write
        // after a reset, wait for GRBL to greet (or the time to run out) before sending more
        if resetting_until.is_some_and(|t| Instant::now() < t) {
            continue;
        }
        resetting_until = None;
        // buffered: as many lines as fit in GRBL's receive buffer, so its planner never runs dry
        let mut batch = String::new();
        while let Some(line) = queue.front() {
            if proto != Proto::Grbl && (soft_paused || !in_flight.is_empty()) {
                break;
            }
            if !can_send(line, &in_flight, rx_buffer) {
                break;
            }
            let line = queue.pop_front().unwrap();
            in_flight.push_back(Sent { bytes: line.len() + 1, sys: line.starts_with('$'), n: if in_job { job_sent + 1 } else { 0 }, text: line.clone() });
            batch.push_str(&line);
            batch.push('\n');
            if in_job {
                job_sent += 1;
            } else {
                emit(Ev::Sent(line), &tx);
            }
        }
        if !batch.is_empty() && write_retry(p, batch.as_bytes()).is_err() {
            port = None;
            emit(Ev::Disconnected(tr("Collegamento perso").into()), &tx);
            continue;
        }
        // how far the head really is, now and then
        if in_job && last_progress.elapsed() >= Duration::from_millis(PROGRESS_EVERY_MS) {
            last_progress = Instant::now();
            let done = lines_done(job_acked, planner_free, planner_total).min(job_total);
            if done != progress_shown {
                progress_shown = done;
                emit(Ev::Progress(done, job_total), &tx);
            }
        }
        // Marlin / ping-pong: the end is the last answer (after M400 for Marlin, which answers
        // once the moves are done); there is no status to wait for
        if proto != Proto::Grbl {
            if in_job && queue.is_empty() && in_flight.is_empty() {
                if proto == Proto::Marlin && !m400_sent {
                    queue.push_back("M400".into());
                    m400_sent = true;
                } else {
                    in_job = false;
                    m400_sent = false;
                    emit(Ev::JobDone(job_errors), &tx);
                }
            }
            if !in_job {
                m400_sent = false;
            }
            // the position now and then, when nothing waits for an answer
            if proto == Proto::Marlin && in_flight.is_empty() && last_status.elapsed() > Duration::from_millis(MARLIN_POS_EVERY_MS) {
                last_status = Instant::now();
                if write_retry(p, format!("{MARLIN_POS_CMD}\n").as_bytes()).is_ok() {
                    in_flight.push_back(Sent { bytes: MARLIN_POS_CMD.len() + 1, sys: false, n: 0, text: MARLIN_POS_CMD.into() });
                }
            }
        } else {
            // every line has gone out and been answered: wait for the head to stop (Idle)
            if in_job && queue.is_empty() && in_flight.is_empty() && draining.is_none() {
                draining = Some(Instant::now());
            }
            let every = if draining.is_some() { DRAIN_POLL_MS } else { 300 };
            if last_status.elapsed() > Duration::from_millis(every) {
                last_status = Instant::now();
                let _ = write_retry(p, b"?");
            }
        }
        // a laser that answered before and has gone quiet (not even the status) is said once
        if heard && !silent_warned && last_rx.elapsed() > Duration::from_secs(SILENT_WARN_SECS) {
            silent_warned = true;
            emit(Ev::Received(trf("Il laser non risponde da {} secondi: controlla cavo USB e alimentazione.", &[&SILENT_WARN_SECS])), &tx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(l: &Laser, secs: u64, mut f: impl FnMut(&Ev) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            for e in l.poll() {
                match &e {
                    Ev::Received(t) => println!("HW < {t}"),
                    Ev::Sent(t) => println!("HW > {t}"),
                    Ev::Status { state, pos, .. } => println!("HW status {state} {pos:?}"),
                    Ev::Connected(p) => println!("HW connected {p}"),
                    Ev::Disconnected(r) => println!("HW disconnected {r}"),
                    Ev::Progress(a, b) => println!("HW progress {a}/{b}"),
                    Ev::JobDone(_) | Ev::JobFailed(_) => println!("HW job done"),
                    Ev::PortProblem(m) => println!("HW port problem {m}"),
                    Ev::PortDenied(p) => println!("HW port denied {p}"),
                }
                if f(&e) {
                    return true;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn buffered_streaming_fills_grbl_buffer() {
        let sent = |bytes: usize, sys: bool| Sent { bytes, sys, n: 0, text: String::new() };
        let mut f: VecDeque<Sent> = VecDeque::new();
        assert!(can_send("G1 X10S500", &f, RX_BUFFER));
        // 11 lines of 11 bytes (newline included) fit in 127, the 12th waits for an "ok"
        for _ in 0..11 {
            assert!(can_send("G1 X1.2345", &f, RX_BUFFER));
            f.push_back(sent(11, false));
        }
        assert!(!can_send("G1 X1.2345", &f, RX_BUFFER));
        f.pop_front();
        assert!(can_send("G1 X1.2345", &f, RX_BUFFER));
        // "$" commands go alone
        assert!(!can_send("$X", &f, RX_BUFFER));
        f.clear();
        assert!(can_send("$X", &f, RX_BUFFER));
        f.push_back(sent(3, true));
        assert!(!can_send("G0 X0", &f, RX_BUFFER));
    }

    #[test]
    fn progress_counts_what_the_head_has_done() {
        // 100 lines taken, 15 still in the planner (no Bf report): 85 done
        assert_eq!(lines_done(100, None, PLANNER_BLOCKS), 85);
        // Bf says 10 of 15 free: 5 waiting
        assert_eq!(lines_done(100, Some(10), 15), 95);
        assert_eq!(lines_done(3, None, 15), 0);
    }

    #[test]
    fn marlin_position_is_read() {
        assert_eq!(parse_m114("X:10.00 Y:20.50 Z:0.00 E:0.00 Count X:800 Y:1640 Z:0"), Some(([10.0, 20.5], Some(0.0))));
        assert_eq!(parse_m114("ok"), None);
    }

    #[test]
    fn grbl_answers_are_explained() {
        assert!(error_is_ok("error:15"));
        assert!(!error_is_ok("error:1"));
        assert_eq!(code_of("error:22"), Some(22));
        assert_eq!(code_of("ALARM:3"), Some(3));
        assert!(!error_text(9).is_empty());
        assert!(!alarm_text(2).is_empty());
    }

    #[test]
    fn auto_search_tries_only_usb_ports() {
        let ports: Vec<String> = ["/dev/cu.Bluetooth-Incoming-Port", "/dev/cu.debug-console", "/dev/cu.JBLCharge3",
            "/dev/cu.JBLTUNE510BT", "/dev/cu.usbserial-10", "/dev/tty.usbserial-10"].iter().map(|s| s.to_string()).collect();
        if !cfg!(windows) {
            assert_eq!(crate::app::auto_port_order("", &ports), vec!["/dev/cu.usbserial-10".to_string()]);
        }
        assert_eq!(crate::app::auto_port_order("/dev/cu.JBLCharge3", &ports), vec!["/dev/cu.JBLCharge3".to_string()]);
    }

    /// Real-hardware check of the streaming worker, run on request with BF_PORT set.
    /// Connects, reads the status and build info, then disconnects; nothing moves.
    #[test]
    #[ignore]
    fn hw_worker_connects_and_queries() {
        let port = std::env::var("BF_PORT").expect("BF_PORT");
        let l = Laser::new(eframe::egui::Context::default());
        l.send(Cmd::Connect(port, 115200));
        assert!(wait_for(&l, 3, |e| matches!(e, Ev::Connected(_))));
        assert!(wait_for(&l, 4, |e| matches!(e, Ev::Status { .. })), "no status report");
        l.send(Cmd::Lines(vec!["$I".into(), "$G".into()], false));
        assert!(wait_for(&l, 4, |e| matches!(e, Ev::Received(t) if t.starts_with("[GC:"))), "no $G answer");
        l.send(Cmd::Disconnect);
        assert!(wait_for(&l, 2, |e| matches!(e, Ev::Disconnected(_))));
    }

    /// Real-hardware motion check (beam off, every move S0), run on request with BF_PORT set:
    /// unlock, jog, box frame and shapes-only frame of two squares, then back to where it started.
    #[test]
    #[ignore]
    fn hw_motion_frames_with_beam_off() {
        use crate::gcode::*;
        use crate::model::*;
        let port = std::env::var("BF_PORT").expect("BF_PORT");
        let l = Laser::new(eframe::egui::Context::default());
        l.send(Cmd::Connect(port, 115200));
        assert!(wait_for(&l, 3, |e| matches!(e, Ev::Connected(_))));
        let mut start = [0.0, 0.0];
        assert!(wait_for(&l, 4, |e| if let Ev::Status { pos: Some(p), .. } = e { start = *p; true } else { false }));
        let idle = |l: &Laser| wait_for(l, 30, |e| matches!(e, Ev::Status { state, .. } if state == "Idle"));
        let run = |l: &Laser, lines: Vec<String>| {
            assert!(lines.iter().all(|x| !x.contains("M3") && !x.contains("M4") && (!x.starts_with("G1") || x.contains("S0"))));
            l.send(Cmd::Lines(lines, true));
            assert!(wait_for(l, 30, |e| matches!(e, Ev::JobDone(_))), "job not acknowledged");
            std::thread::sleep(Duration::from_millis(400));
            assert!(idle(l), "machine did not return to Idle");
        };
        l.send(Cmd::Lines(vec!["$X".into()], false));
        std::thread::sleep(Duration::from_millis(300));
        run(&l, vec![jog_line(false, 10.0, 10.0, 3000.0)]);
        run(&l, vec![jog_line(false, -10.0, -10.0, 3000.0)]);
        let mut doc = Document::default();
        doc.add_shape(Shape::new(0, Geometry::Rect { w: 10.0, h: 10.0, radius: 0.0 }, 0, 30.0, 30.0));
        doc.add_shape(Shape::new(0, Geometry::Rect { w: 10.0, h: 10.0, radius: 0.0 }, 0, 70.0, 60.0));
        let opts = JobOptions { start_from: StartFrom::AbsoluteCoords, job_origin: 6, selected_only: false, optimize: true, selection_origin: false };
        let job = plan(&doc, &[], &opts);
        let f = frame_gcode(&doc, &job, &opts, 3000.0, "0");
        println!("HW frame {f:?}");
        run(&l, f);
        let o = outline_frame_gcode(&doc, &job, &opts, 0.0, "0");
        println!("HW outline {o:?}");
        run(&l, o);
        run(&l, vec![jog_line(true, start[0], start[1], 3000.0)]);
        l.send(Cmd::Disconnect);
        assert!(wait_for(&l, 2, |e| matches!(e, Ev::Disconnected(_))));
    }
}
