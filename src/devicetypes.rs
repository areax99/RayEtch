//! Laser types besides GRBL (the person, 25 December 2026): Marlin, G-code personalizzato, Ruida
//! and Galvo (JCZ / EZCad2 boards). All four are *untested on real machines*.
//!
//! - Marlin (Protocol_Marlin: ctor 0x10062c4b4 — 250000 baud, S_Scale 255, buffer 127;
//!   GetLaserOnOffCommand 0x10062ca60 — "M05" off; EmitMoveOrCut 0x10062d4c8 — " I S" inline
//!   power): the job's G-code with "M3 I" for the beam (inline power), dwell in seconds as G4 S,
//!   no GRBL header or M2; sent one line at a time (laser.rs Proto::Marlin).
//! - G-code personalizzato: the person's own header, footer and beam on/off lines in place of
//!   GRBL's, S scaled to the device's S max.
//! - Ruida: an .rd job (the controller's binary language), every byte scrambled the original's
//!   way (Obfuscator_Ruida::Encode 0x100a0c7a8: bits 0 and 7 swapped, xor 0x88, +1), saved to a
//!   file for the panel's USB stick or sent over the network (UDP 50200, checksum first, an ack
//!   per packet). The command bytes come from the openly documented protocol, not decoded here.
//! - Galvo: the job as JCZ list commands (12 bytes: a 16-bit command and five 16-bit values,
//!   little-endian; Protocol_JCZFiber_Thread::WriteCommand 0x100a716bc), sent over USB to the
//!   board 0x9588:0x9899 (GetSupportedUSBIDs 0x100a65d40) in packets of 256 commands
//!   (galvo.rs). The command numbers come from the openly documented protocol.

use crate::gcode::{Job, JobOptions, MoveKind};
use crate::model::{Device, Document};
use serde::{Deserialize, Serialize};

pub const MARLIN: &str = "Marlin";
pub const CUSTOM: &str = "G-code personalizzato";
pub const RUIDA: &str = "Ruida";
pub const GALVO: &str = "Galvo (JCZ / EZCad2)";

/// How a laser type is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Grbl,
    Marlin,
    Custom,
    Ruida,
    Galvo,
    NoMachine,
}

pub fn kind(d: &Device) -> Kind {
    match d.controller.as_str() {
        MARLIN => Kind::Marlin,
        CUSTOM => Kind::Custom,
        RUIDA => Kind::Ruida,
        GALVO => Kind::Galvo,
        c if c == crate::devices::NO_MACHINE => Kind::NoMachine,
        _ => Kind::Grbl,
    }
}

/// Talks over the serial port with G-code (GRBL, Marlin, custom).
pub fn is_serial_gcode(d: &Device) -> bool {
    matches!(kind(d), Kind::Grbl | Kind::Marlin | Kind::Custom)
}

/// G-code personalizzato's templates (device settings).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CustomGcode {
    /// lines sent before the job (the GRBL header is left out)
    pub header: String,
    /// lines sent after the job
    pub footer: String,
    /// the beam on (in place of M3 / M4)
    pub laser_on: String,
    /// the beam off (in place of M5)
    pub laser_off: String,
    /// lines sent one at a time, each waiting for "ok" (off: GRBL's buffered streaming)
    pub ping_pong: bool,
}

impl Default for CustomGcode {
    fn default() -> Self {
        CustomGcode { header: "G21\nG90".into(), footer: "M5".into(), laser_on: "M4".into(), laser_off: "M5".into(), ping_pong: false }
    }
}

/// Defaults a type brings when it is picked (baud, S max), as the original's protocols do.
pub fn apply_type_defaults(d: &mut Device) {
    match kind(d) {
        Kind::Marlin => {
            d.baud = 250000;
            d.s_max = 255.0;
            d.dynamic_power = false;
        }
        Kind::Ruida => {
            // DSP lasers home to the back right corner: that is their origin
            d.origin = crate::model::OriginCorner::RearRight;
        }
        Kind::Galvo => {
            d.width = d.galvo.lens_mm;
            d.height = d.galvo.lens_mm;
        }
        _ => {}
    }
}

// ------------------------------------------------------------------ G-code flavours

/// The job's GRBL G-code turned into the device type's own.
pub fn flavor_gcode(g: &str, d: &Device) -> String {
    match kind(d) {
        Kind::Marlin => marlin(g),
        Kind::Custom => custom(g, &d.custom_gcode),
        _ => g.to_string(),
    }
}

fn is_beam_on(t: &str) -> bool {
    t == "M3" || t == "M4" || t == "M03" || t == "M04"
}
fn is_beam_off(t: &str) -> bool {
    t == "M5" || t == "M05"
}

/// "G4 P0.000250" (GRBL: seconds) → "G4 S0.000250" (Marlin: P is milliseconds).
fn dwell_seconds(t: &str) -> Option<String> {
    let rest = t.strip_prefix("G4 P")?;
    Some(format!("G4 S{rest}"))
}

fn marlin(g: &str) -> String {
    let mut out = String::with_capacity(g.len());
    for line in g.lines() {
        let t = line.trim();
        let new = if t.starts_with("G00 G17 G40 G21 G54") {
            "G21".to_string()
        } else if is_beam_on(t) {
            // inline power: every G1's S sets the beam (Marlin LASER_POWER_INLINE)
            "M3 I".to_string()
        } else if t.starts_with("M3 S") {
            // a dot: constant power
            t.replacen("M3 S", "M3 I S", 1)
        } else if let Some(d) = dwell_seconds(t) {
            d
        } else if t == "M2" {
            // Marlin has no M2: wait for the moves to end
            "M400".to_string()
        } else {
            t.to_string()
        };
        out.push_str(&new);
        out.push('\n');
    }
    out
}

fn custom(g: &str, c: &CustomGcode) -> String {
    let mut out = String::with_capacity(g.len());
    for l in c.header.lines().filter(|l| !l.trim().is_empty()) {
        out.push_str(l.trim());
        out.push('\n');
    }
    for line in g.lines() {
        let t = line.trim();
        if t.starts_with("G00 G17 G40 G21 G54") || t == "M2" {
            continue;
        }
        let new = if is_beam_on(t) {
            c.laser_on.trim().to_string()
        } else if is_beam_off(t) {
            c.laser_off.trim().to_string()
        } else {
            t.to_string()
        };
        if !new.is_empty() {
            out.push_str(&new);
            out.push('\n');
        }
    }
    for l in c.footer.lines().filter(|l| !l.trim().is_empty()) {
        out.push_str(l.trim());
        out.push('\n');
    }
    out
}

// ------------------------------------------------------------------ Ruida

/// Settings of a Ruida controller (device settings).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct RuidaSettings {
    /// the controller's address on the network (empty: save the file only)
    pub ip: String,
    /// the scramble key (0x88 on almost every model; 0x11 on a few older ones)
    pub magic: u8,
}

impl Default for RuidaSettings {
    fn default() -> Self {
        RuidaSettings { ip: String::new(), magic: 0x88 }
    }
}

/// The original's byte scramble (Obfuscator_Ruida::Encode 0x100a0c7a8).
pub fn ruida_encode(b: u8, magic: u8) -> u8 {
    let swapped = (b & 0x7E) | (b >> 7) | (b << 7);
    (swapped ^ magic).wrapping_add(1)
}

#[allow(dead_code)]
pub fn ruida_decode(b: u8, magic: u8) -> u8 {
    let s = b.wrapping_sub(1) ^ magic;
    (s & 0x7E) | (s >> 7) | (s << 7)
}

/// A number in Ruida's 5-byte form: 35 bits, 7 per byte, high first (µm, µm/s).
fn abs5(v: i64) -> [u8; 5] {
    let v = (v as u64) & 0x7_FFFF_FFFF;
    [((v >> 28) & 0x7F) as u8, ((v >> 21) & 0x7F) as u8, ((v >> 14) & 0x7F) as u8, ((v >> 7) & 0x7F) as u8, (v & 0x7F) as u8]
}

/// A power in Ruida's 2-byte form: percent of 0x3FFF.
fn power2(pct: f64) -> [u8; 2] {
    let p = ((pct.clamp(0.0, 100.0) / 100.0) * 16383.0).round() as u16;
    [((p >> 7) & 0x7F) as u8, (p & 0x7F) as u8]
}

fn um(mm: f64) -> i64 {
    (mm * 1000.0).round() as i64
}

/// The job as an .rd program, not scrambled yet.
pub fn ruida_program(doc: &Document, job: &Job, opts: &JobOptions) -> Vec<u8> {
    let mut b: Vec<u8> = Vec::new();
    let at = |p| crate::gcode::to_machine(doc, job, opts, p);
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for m in &job.moves {
        let q = at(m.to);
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    if job.moves.is_empty() {
        lo = [0.0; 2];
        hi = [0.0; 2];
    }
    let xy = |b: &mut Vec<u8>, p: [f64; 2]| {
        b.extend(abs5(um(p[0])));
        b.extend(abs5(um(p[1])));
    };
    // header: the job's box and each layer's settings
    b.extend([0xD8, 0x12, 0xF0, 0xF1, 0x02, 0x00, 0xD8, 0x00]);
    b.extend([0xE7, 0x06]);
    b.extend([0u8; 10]);
    b.extend([0xE7, 0x03]);
    xy(&mut b, lo);
    b.extend([0xE7, 0x07]);
    xy(&mut b, hi);
    let mut layers: Vec<usize> = job.sections.iter().map(|s| s.0).collect();
    layers.dedup();
    let mut seen = Vec::new();
    for l in layers.iter().copied() {
        if seen.contains(&l) {
            continue;
        }
        seen.push(l);
    }
    for (i, l) in seen.iter().enumerate() {
        let cs = &doc.layers[*l];
        let i = i as u8;
        b.extend([0xC9, 0x04, i]);
        b.extend(abs5(um(cs.speed / 60.0)));
        b.extend([0xC6, 0x31, i]);
        b.extend(power2(cs.min_power.min(cs.max_power)));
        b.extend([0xC6, 0x32, i]);
        b.extend(power2(cs.max_power));
        let c = crate::canvas::layer_color(*l);
        let rgb = (c.r() as i64) | ((c.g() as i64) << 8) | ((c.b() as i64) << 16);
        b.extend([0xCA, 0x06, i]);
        b.extend(abs5(rgb));
    }
    b.extend([0xCA, 0x22, seen.len().saturating_sub(1) as u8]);
    // body: per section its layer's speed and power, then the moves
    let mut sec = job.sections.iter().peekable();
    let mut last_power = -1.0;
    for (k, m) in job.moves.iter().enumerate() {
        while let Some(&&(layer, _, _, start)) = sec.peek() {
            if start != k {
                break;
            }
            sec.next();
            let cs = &doc.layers[layer];
            let i = seen.iter().position(|x| *x == layer).unwrap_or(0) as u8;
            b.extend([0xCA, 0x01, 0x00, 0xCA, 0x02, i]);
            b.extend([0xC9, 0x02]);
            b.extend(abs5(um(cs.speed / 60.0)));
            last_power = -1.0;
        }
        let q = at(m.to);
        match m.kind {
            MoveKind::Rapid | MoveKind::Travel => {
                b.push(0x88);
                xy(&mut b, q);
            }
            MoveKind::Cut | MoveKind::Dot { .. } => {
                if (m.power - last_power).abs() > 0.01 {
                    b.extend([0xC6, 0x01]);
                    b.extend(power2(m.power));
                    b.extend([0xC6, 0x02]);
                    b.extend(power2(m.power));
                    last_power = m.power;
                }
                b.push(0xA8);
                xy(&mut b, q);
            }
        }
    }
    b.push(0xD7);
    b
}

/// The .rd file as it is stored: every byte scrambled.
pub fn ruida_file(doc: &Document, job: &Job, opts: &JobOptions) -> Vec<u8> {
    let magic = doc.device.ruida.magic;
    ruida_program(doc, job, opts).into_iter().map(|b| ruida_encode(b, magic)).collect()
}

/// Ruida's UDP port, the port it answers to, the payload per packet and the wait for each ack.
pub const RUIDA_PORT: u16 = 50200;
pub const RUIDA_REPLY_PORT: u16 = 40200;
pub const RUIDA_CHUNK: usize = 1000;
pub const RUIDA_ACK_MS: u64 = 3000;

/// Send a scrambled program to the controller: each packet is a 2-byte checksum (the sum of
/// its scrambled bytes, high first) then the bytes; the controller answers 0xC6 (scrambled) to
/// take the next one. Blocking; run on a thread of its own.
pub fn ruida_send(ip: &str, magic: u8, data: &[u8]) -> Result<(), String> {
    use std::net::UdpSocket;
    let sock = UdpSocket::bind(("0.0.0.0", RUIDA_REPLY_PORT)).or_else(|_| UdpSocket::bind("0.0.0.0:0")).map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(std::time::Duration::from_millis(RUIDA_ACK_MS))).ok();
    let addr = format!("{ip}:{RUIDA_PORT}");
    let ack = ruida_encode(0xC6, magic);
    for chunk in data.chunks(RUIDA_CHUNK) {
        let sum: u32 = chunk.iter().map(|b| *b as u32).sum();
        let mut pkt = vec![((sum >> 8) & 0xFF) as u8, (sum & 0xFF) as u8];
        pkt.extend_from_slice(chunk);
        let mut tries = 0;
        loop {
            sock.send_to(&pkt, &addr).map_err(|e| e.to_string())?;
            let mut buf = [0u8; 64];
            match sock.recv_from(&mut buf) {
                Ok((n, _)) if n >= 1 && buf[0] == ack => break,
                Ok(_) | Err(_) => {
                    tries += 1;
                    if tries >= 3 {
                        return Err(crate::i18n::tr("il controller Ruida non risponde").into());
                    }
                }
            }
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ Galvo

/// Settings of a galvo (JCZ) laser (device settings).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct GalvoSettings {
    /// the lens's field, mm (the work area is this square)
    pub lens_mm: f64,
    /// pulse frequency, kHz
    pub freq_khz: f64,
    /// travel (jump) speed, mm/s
    pub jump_speed: f64,
    /// delays, µs
    pub laser_on_delay: f64,
    pub laser_off_delay: f64,
    pub jump_delay: f64,
    pub polygon_delay: f64,
    /// mirror the X / Y axes
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Default for GalvoSettings {
    fn default() -> Self {
        GalvoSettings { lens_mm: 110.0, freq_khz: 30.0, jump_speed: 4000.0, laser_on_delay: 100.0, laser_off_delay: 100.0, jump_delay: 200.0, polygon_delay: 100.0, flip_x: false, flip_y: false }
    }
}

/// JCZ list commands (open protocol; the numbers aren't decoded from the original).
pub mod jcz {
    pub const JUMP_TO: u16 = 0x8001;
    pub const END_OF_LIST: u16 = 0x8002;
    pub const DELAY: u16 = 0x8004;
    pub const MARK_TO: u16 = 0x8005;
    pub const JUMP_SPEED: u16 = 0x8006;
    pub const LASER_ON_DELAY: u16 = 0x8007;
    pub const LASER_OFF_DELAY: u16 = 0x8008;
    pub const MARK_FREQ: u16 = 0x800A;
    pub const MARK_POWER: u16 = 0x800B;
    pub const MARK_SPEED: u16 = 0x800C;
    pub const JUMP_DELAY: u16 = 0x800D;
    pub const POLYGON_DELAY: u16 = 0x800F;
    pub const READY_MARK: u16 = 0x8051;
    // single commands
    pub const DISABLE_LASER: u16 = 0x0002;
    pub const ENABLE_LASER: u16 = 0x0004;
    pub const EXECUTE_LIST: u16 = 0x0005;
    pub const GET_VERSION: u16 = 0x0007;
    pub const GET_LIST_STATUS: u16 = 0x000A;
    pub const RESET_LIST: u16 = 0x0012;
    pub const SET_END_OF_LIST: u16 = 0x0019;
    pub const STOP_EXECUTE: u16 = 0x001F;
    pub const STOP_LIST: u16 = 0x0020;
    #[allow(dead_code)]
    pub const WRITE_PORT: u16 = 0x0021;
}

pub type JczCmd = [u16; 6];

/// A design point (mm) as galvo units: the lens field over 0..65535, its middle at 0x8000.
pub fn galvo_xy(d: &Device, p: [f64; 2]) -> (u16, u16) {
    let g = &d.galvo;
    let lens = g.lens_mm.max(1.0);
    let k = 65535.0 / lens;
    let mut x = (p[0] - d.width / 2.0) * k;
    let mut y = (p[1] - d.height / 2.0) * k;
    if g.flip_x {
        x = -x;
    }
    if g.flip_y {
        y = -y;
    }
    ((x + 32767.5).round().clamp(0.0, 65535.0) as u16, (y + 32767.5).round().clamp(0.0, 65535.0) as u16)
}

/// mm/s as the board's speed unit (galvo units per ms; *estimated*).
pub fn galvo_speed(d: &Device, mm_s: f64) -> u16 {
    (mm_s * 65535.0 / d.galvo.lens_mm.max(1.0) / 1000.0).round().clamp(1.0, 65535.0) as u16
}

/// The job as JCZ list commands.
pub fn galvo_list(doc: &Document, job: &Job) -> Vec<JczCmd> {
    use jcz::*;
    let d = &doc.device;
    let g = &d.galvo;
    let mut v: Vec<JczCmd> = vec![
        [READY_MARK, 0, 0, 0, 0, 0],
        [JUMP_SPEED, galvo_speed(d, g.jump_speed), 0, 0, 0, 0],
        [LASER_ON_DELAY, (g.laser_on_delay.max(0.0)) as u16, 0, 0, 0, 0],
        [LASER_OFF_DELAY, (g.laser_off_delay.max(0.0)) as u16, 0, 0, 0, 0],
        [JUMP_DELAY, (g.jump_delay.max(0.0) / 10.0) as u16, 0, 0, 0, 0],
        [POLYGON_DELAY, (g.polygon_delay.max(0.0) / 10.0) as u16, 0, 0, 0, 0],
    ];
    // the frequency as the period in 50 ns ticks (*estimated*)
    let period = (20_000.0 / g.freq_khz.max(1.0)).round().clamp(1.0, 65535.0) as u16;
    v.push([MARK_FREQ, period, 0, 0, 0, 0]);
    let mut last = (0x8000u16, 0x8000u16);
    let (mut speed, mut power) = (-1.0f64, -1.0f64);
    for m in &job.moves {
        let (x, y) = galvo_xy(d, m.to);
        let dist = ((x as f64 - last.0 as f64).hypot(y as f64 - last.1 as f64)).min(65535.0) as u16;
        match m.kind {
            MoveKind::Rapid | MoveKind::Travel => v.push([JUMP_TO, x, y, 0, dist, 0]),
            MoveKind::Cut | MoveKind::Dot { .. } => {
                if (m.speed - speed).abs() > 0.01 {
                    v.push([MARK_SPEED, galvo_speed(d, m.speed / 60.0), 0, 0, 0, 0]);
                    speed = m.speed;
                }
                if (m.power - power).abs() > 0.01 {
                    // percent of 4095 (*estimated*)
                    v.push([MARK_POWER, (m.power.clamp(0.0, 100.0) / 100.0 * 4095.0).round() as u16, 0, 0, 0, 0]);
                    power = m.power;
                }
                if let MoveKind::Dot { us } = m.kind {
                    v.push([JUMP_TO, x, y, 0, dist, 0]);
                    v.push([MARK_TO, x, y, 0, 0, 0]);
                    v.push([DELAY, (us / 10).min(65535) as u16, 0, 0, 0, 0]);
                } else {
                    v.push([MARK_TO, x, y, 0, dist, 0]);
                }
            }
        }
        last = (x, y);
    }
    v.push([END_OF_LIST, 0, 0, 0, 0, 0]);
    v
}

/// 12 bytes of one command, little-endian.
pub fn jcz_bytes(c: &JczCmd) -> [u8; 12] {
    let mut b = [0u8; 12];
    for (i, w) in c.iter().enumerate() {
        b[i * 2] = (*w & 0xFF) as u8;
        b[i * 2 + 1] = (*w >> 8) as u8;
    }
    b
}

/// Packets of 256 commands (3072 bytes), the last one padded with no-op delays.
pub fn jcz_packets(list: &[JczCmd]) -> Vec<Vec<u8>> {
    list.chunks(256)
        .map(|c| {
            let mut p = Vec::with_capacity(3072);
            for cmd in c {
                p.extend(jcz_bytes(cmd));
            }
            while p.len() < 3072 {
                p.extend(jcz_bytes(&[jcz::DELAY, 0, 0, 0, 0, 0]));
            }
            p
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruida_scramble_round_trips() {
        for b in 0..=255u8 {
            assert_eq!(ruida_decode(ruida_encode(b, 0x88), 0x88), b);
        }
        // the original's rule: bits 0 and 7 swapped, xor, +1
        assert_eq!(ruida_encode(0x01, 0x88), (0x80u8 ^ 0x88).wrapping_add(1));
        assert_eq!(abs5(1000), [0, 0, 0, 7, 104]);
        assert_eq!(power2(100.0), [0x7F, 0x7F]);
    }

    #[test]
    fn marlin_and_custom_flavours() {
        let g = "G00 G17 G40 G21 G54\nG90\nM4\nG0 X1Y1\nG1 X2S127F600\nM3 S255\nG4 P0.0005\nM5\nM5\nM2\n";
        let m = marlin(g);
        assert!(m.contains("G21\n") && m.contains("M3 I\n") && m.contains("M3 I S255") && m.contains("G4 S0.0005") && m.contains("M400"));
        assert!(!m.contains("G54") && !m.contains("M2\n"));
        let c = custom(g, &CustomGcode { header: "; mine\nG21".into(), footer: "M5\nG0 X0 Y0".into(), laser_on: "M106".into(), laser_off: "M107".into(), ping_pong: false });
        assert!(c.starts_with("; mine\nG21\n") && c.contains("M106\n") && c.contains("M107\n") && c.ends_with("G0 X0 Y0\n"));
    }

    #[test]
    fn galvo_points_and_packets() {
        let mut d = Device::default();
        d.galvo.lens_mm = 100.0;
        d.width = 100.0;
        d.height = 100.0;
        assert_eq!(galvo_xy(&d, [50.0, 50.0]), (32768, 32768));
        assert_eq!(galvo_xy(&d, [0.0, 0.0]).0, 0);
        let p = jcz_packets(&vec![[jcz::JUMP_TO, 1, 2, 0, 0, 0]; 300]);
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|x| x.len() == 3072));
        assert_eq!(&p[0][..4], &[0x01, 0x80, 1, 0]);
    }
}
