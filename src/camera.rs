//! Cameras: the settings of each camera, the pictures they take and how a picture is laid flat on
//! the work area (the Telecamere/Sovrapposizioni panel and its windows are in camera_ui.rs,
//! Telecamera Stampa e taglia in camera_pnc.rs).
//!
//! As in the original (UserDeviceCamera, UserDeviceCameraCalibration, UserDeviceCameraAlignment,
//! CameraReproject; reference: the LightBurn 2.3 camera pages the person pointed to), each laser
//! has its own cameras; each camera has a source (USB or a network address sending MJPEG or single
//! JPEG frames), a mount (dall'alto, fixed above the bed, or sulla testa, moving with the head), a
//! lens calibration (the lens's bending corrected) and a workspace alignment (where the corrected
//! picture's points are on the bed). A picture taken is laid on the bed as an overlay, one per
//! mount type, shown under the design with its own opacity.
//!
//! RayEtch's own maths, not the original's: the lens is corrected with a radial model (one or two
//! coefficients) found from points the person marks along lines that are straight in reality (the
//! plumb-line method) instead of the original's AprilTag sheet; the alignment is a perspective fit
//! (homography, least squares when more than four points) from the crosshairs of a burned pattern
//! the person clicks in order (the original's manual alignment).
//!
//! A camera is only opened once the person adds or connects one; a --screenshot check never
//! opens one.

use crate::app::RayEtch;
use crate::i18n::tr;
use crate::model::*;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The longest side of an overlay, in pixels.
pub const OVERLAY_MAX_PX: usize = 3000;
/// The overlay's resolution never goes past this many pixels per mm.
pub const OVERLAY_MAX_DPM: f64 = 10.0;
/// The opacity slider's lowest value, as in the original (10 %).
pub const OPACITY_MIN: f32 = 0.1;
/// A head move counts as arrived within this distance, mm.
pub const ARRIVE_MM: f64 = 0.3;
/// Longest wait for one head move, seconds.
pub const MOVE_TIMEOUT_S: f64 = 60.0;
/// Head captures overlap by this share of the picture.
pub const HEAD_OVERLAP: f64 = 0.2;
/// The preview frame rates offered (Avanzate › FPS anteprima).
pub const FPS_CHOICES: [f64; 7] = [0.5, 1.0, 2.5, 5.0, 10.0, 15.0, 30.0];
/// Network cameras: connection and read timeouts.
pub const NET_TIMEOUT_MS: u64 = 4000;

// ------------------------------------------------------------------ settings

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Source {
    /// a USB camera, by the name the system gives it
    Usb(String),
    /// a network camera: an http:// address sending MJPEG or a JPEG per request
    Network(String),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mount {
    Overhead,
    Head,
}

impl Mount {
    pub fn index(self) -> usize {
        match self {
            Mount::Overhead => 0,
            Mount::Head => 1,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Mount::Overhead => tr("Telecamera dall'alto"),
            Mount::Head => tr("Telecamera sulla testa"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum LensModel {
    /// already corrected (precalibrata): nothing done
    None,
    /// one radial coefficient
    Simple,
    /// two radial coefficients
    Extended,
}

/// The lens correction: a corrected point p goes to the raw picture at c + (p − c)(1 + k1 r² + k2 r⁴),
/// r being the distance from the centre c over half the picture's diagonal.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Lens {
    pub model: LensModel,
    pub k1: f64,
    pub k2: f64,
}

impl Default for Lens {
    fn default() -> Self {
        Lens { model: LensModel::None, k1: 0.0, k2: 0.0 }
    }
}

impl Lens {
    pub fn coeffs(&self) -> (f64, f64) {
        match self.model {
            LensModel::None => (0.0, 0.0),
            LensModel::Simple => (self.k1, 0.0),
            LensModel::Extended => (self.k1, self.k2),
        }
    }

    /// Corrected → raw, in picture pixels of a `w` × `h` picture.
    pub fn distort(&self, p: [f64; 2], w: f64, h: f64) -> [f64; 2] {
        let (k1, k2) = self.coeffs();
        if k1 == 0.0 && k2 == 0.0 {
            return p;
        }
        let (cx, cy, hd) = (w / 2.0, h / 2.0, (w * w + h * h).sqrt() / 2.0);
        let (dx, dy) = ((p[0] - cx) / hd, (p[1] - cy) / hd);
        let r2 = dx * dx + dy * dy;
        let f = 1.0 + k1 * r2 + k2 * r2 * r2;
        [cx + dx * f * hd, cy + dy * f * hd]
    }

    /// Raw → corrected (the inverse, by fixed-point steps).
    pub fn undistort(&self, p: [f64; 2], w: f64, h: f64) -> [f64; 2] {
        let (k1, k2) = self.coeffs();
        if k1 == 0.0 && k2 == 0.0 {
            return p;
        }
        let (cx, cy, hd) = (w / 2.0, h / 2.0, (w * w + h * h).sqrt() / 2.0);
        let (rx, ry) = ((p[0] - cx) / hd, (p[1] - cy) / hd);
        let (mut ux, mut uy) = (rx, ry);
        for _ in 0..20 {
            let r2 = ux * ux + uy * uy;
            let f = 1.0 + k1 * r2 + k2 * r2 * r2;
            if f.abs() < 1e-6 {
                break;
            }
            ux = rx / f;
            uy = ry / f;
        }
        [cx + ux * hd, cy + uy * hd]
    }
}

/// The workspace alignment: points of the corrected picture (0..1 across and down) and where they
/// are on the bed (design mm). A head camera also keeps where the head was (design mm).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Alignment {
    pub img: Vec<[f64; 2]>,
    pub bed: Vec<[f64; 2]>,
    pub head_ref: Option<[f64; 2]>,
    /// the picture's size when aligned, pixels (shown in the alignment info)
    pub frame: [usize; 2],
    /// how far, on average, the clicked points are from the fit, mm
    pub rms_mm: f64,
}

/// Regola sovrapposizione: the overlay's size (percent) and shift (mm).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Adjust {
    pub width_pct: f64,
    pub height_pct: f64,
    pub shift_x: f64,
    pub shift_y: f64,
}

impl Default for Adjust {
    fn default() -> Self {
        Adjust { width_pct: 100.0, height_pct: 100.0, shift_x: 0.0, shift_y: 0.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CameraConf {
    pub id: u64,
    pub name: String,
    pub source: Source,
    pub mount: Mount,
    pub fps: f64,
    pub lens: Option<Lens>,
    pub alignment: Option<Alignment>,
    pub adjust: Adjust,
    /// "Incluso nella sovrapposizione" (the eye)
    pub include: bool,
    /// frames thrown away after the camera starts (Nr fotogrammi di riscaldamento)
    pub warmup: u32,
    pub mirror: bool,
    /// quarter turns clockwise
    pub rotate: u8,
    /// Regola immagine: −100..100
    pub brightness: f64,
    pub contrast: f64,
}

impl Default for CameraConf {
    fn default() -> Self {
        CameraConf {
            id: 0,
            name: String::new(),
            source: Source::Usb(String::new()),
            mount: Mount::Overhead,
            fps: 2.5,
            lens: None,
            alignment: None,
            adjust: Adjust::default(),
            include: true,
            warmup: 3,
            mirror: false,
            rotate: 0,
            brightness: 0.0,
            contrast: 0.0,
        }
    }
}

/// The cameras of every laser, by the laser's name.
const CAMERAS_FILE: &str = "cameras.json";

pub fn load_all() -> HashMap<String, Vec<CameraConf>> {
    crate::i18n::load_json(CAMERAS_FILE).unwrap_or_default()
}

// ------------------------------------------------------------------ maths

/// The perspective map taking `from` points onto `to` points (least squares past four points), or
/// None with fewer than four points or three of four on one line.
pub fn homography(from: &[[f64; 2]], to: &[[f64; 2]]) -> Option<[f64; 9]> {
    if from.len() < 4 || from.len() != to.len() {
        return None;
    }
    // normalise both point sets (centred, mean distance √2) for a well-conditioned system
    let norm = |pts: &[[f64; 2]]| {
        let n = pts.len() as f64;
        let (mx, my) = (pts.iter().map(|p| p[0]).sum::<f64>() / n, pts.iter().map(|p| p[1]).sum::<f64>() / n);
        let d = pts.iter().map(|p| (p[0] - mx).hypot(p[1] - my)).sum::<f64>() / n;
        let s = if d > 1e-12 { std::f64::consts::SQRT_2 / d } else { 1.0 };
        (mx, my, s)
    };
    let (fx, fy, fs) = norm(from);
    let (tx, ty, ts) = norm(to);
    let mut ata = [[0.0f64; 8]; 8];
    let mut atb = [0.0f64; 8];
    for (p, q) in from.iter().zip(to) {
        let (x, y) = ((p[0] - fx) * fs, (p[1] - fy) * fs);
        let (u, v) = ((q[0] - tx) * ts, (q[1] - ty) * ts);
        for (row, rhs) in [([x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y], u), ([0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y], v)] {
            for i in 0..8 {
                for j in 0..8 {
                    ata[i][j] += row[i] * row[j];
                }
                atb[i] += row[i] * rhs;
            }
        }
    }
    let h = solve8(ata, atb)?;
    // undo the normalisation: H = T_to⁻¹ · Hn · T_from
    let hn = [h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0];
    let tf = [fs, 0.0, -fs * fx, 0.0, fs, -fs * fy, 0.0, 0.0, 1.0];
    let tti = [1.0 / ts, 0.0, tx, 0.0, 1.0 / ts, ty, 0.0, 0.0, 1.0];
    let m = mul3(&tti, &mul3(&hn, &tf));
    if m[8].abs() < 1e-15 {
        return None;
    }
    let r = m.map(|v| v / m[8]);
    // a degenerate set (three on a line among four) gives a map that folds the picture
    if from.len() == 4 {
        let det = r[0] * (r[4] * r[8] - r[5] * r[7]) - r[1] * (r[3] * r[8] - r[5] * r[6]) + r[2] * (r[3] * r[7] - r[4] * r[6]);
        if det.abs() < 1e-12 || collinear_any(from) || collinear_any(to) {
            return None;
        }
    }
    Some(r)
}

fn collinear_any(p: &[[f64; 2]]) -> bool {
    let span = p.iter().flat_map(|a| p.iter().map(move |b| (a[0] - b[0]).hypot(a[1] - b[1]))).fold(0.0, f64::max).max(1e-12);
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            for k in j + 1..p.len() {
                let cross = (p[j][0] - p[i][0]) * (p[k][1] - p[i][1]) - (p[j][1] - p[i][1]) * (p[k][0] - p[i][0]);
                if cross.abs() < 1e-6 * span * span {
                    return true;
                }
            }
        }
    }
    false
}

fn mul3(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    let mut r = [0.0; 9];
    for i in 0..3 {
        for j in 0..3 {
            r[i * 3 + j] = (0..3).map(|k| a[i * 3 + k] * b[k * 3 + j]).sum();
        }
    }
    r
}

fn solve8(mut a: [[f64; 8]; 8], mut b: [f64; 8]) -> Option<[f64; 8]> {
    for c in 0..8 {
        let p = (c..8).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < 1e-12 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in 0..8 {
            if r != c {
                let f = a[r][c] / a[c][c];
                for k in c..8 {
                    a[r][k] -= f * a[c][k];
                }
                b[r] -= f * b[c];
            }
        }
    }
    let mut x = [0.0; 8];
    for i in 0..8 {
        x[i] = b[i] / a[i][i];
    }
    Some(x)
}

pub fn apply(h: &[f64; 9], p: [f64; 2]) -> [f64; 2] {
    let w = h[6] * p[0] + h[7] * p[1] + h[8];
    [(h[0] * p[0] + h[1] * p[1] + h[2]) / w, (h[3] * p[0] + h[4] * p[1] + h[5]) / w]
}

/// How far points are from being on one straight line: the smaller spread of the points about
/// their best line (pixels²·points).
fn straightness(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len() as f64;
    if n < 3.0 {
        return 0.0;
    }
    let (mx, my) = (pts.iter().map(|p| p[0]).sum::<f64>() / n, pts.iter().map(|p| p[1]).sum::<f64>() / n);
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in pts {
        let (dx, dy) = (p[0] - mx, p[1] - my);
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
    }
    let tr = sxx + syy;
    let det = sxx * syy - sxy * sxy;
    (tr / 2.0 - ((tr * tr / 4.0 - det).max(0.0)).sqrt()).max(0.0)
}

/// The lens correction that makes the marked lines straightest (plumb-line method): `lines` are
/// points in raw picture pixels. Returns the lens and the mean distance of the points from their
/// lines afterwards (pixels).
pub fn fit_lens(lines: &[Vec<[f64; 2]>], w: f64, h: f64, model: LensModel) -> (Lens, f64) {
    let cost = |l: &Lens| -> f64 { lines.iter().filter(|p| p.len() >= 3).map(|pts| straightness(&pts.iter().map(|p| l.undistort(*p, w, h)).collect::<Vec<_>>())).sum() };
    let count: usize = lines.iter().filter(|p| p.len() >= 3).map(|p| p.len()).sum();
    let mut best = Lens { model, k1: 0.0, k2: 0.0 };
    if model != LensModel::None && count > 0 {
        let mut best_c = cost(&best);
        // a coarse sweep, then finer ones round the best value
        let mut step = 0.05;
        let (mut c1, mut c2) = (0.0, 0.0);
        for round in 0..5 {
            let span = if round == 0 { 16 } else { 6 };
            for i in -span..=span {
                let k1 = c1 + i as f64 * step;
                let k2s: Vec<f64> = if model == LensModel::Extended { (-span..=span).map(|j| c2 + j as f64 * step).collect() } else { vec![0.0] };
                for k2 in k2s {
                    let l = Lens { model, k1, k2 };
                    let c = cost(&l);
                    if c < best_c {
                        best_c = c;
                        best = l;
                    }
                }
            }
            c1 = best.k1;
            c2 = best.k2;
            step /= 4.0;
        }
    }
    let c = cost(&best);
    (best, if count > 0 { (c / count as f64).sqrt() } else { 0.0 })
}

/// The picture as RayEtch uses it: mirrored and turned as set, brightness and contrast applied.
#[derive(Clone)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgb: Arc<Vec<u8>>,
    pub seq: u64,
}

pub fn prepare(f: &Frame, c: &CameraConf) -> Frame {
    if !c.mirror && c.rotate % 4 == 0 && c.brightness == 0.0 && c.contrast == 0.0 {
        return f.clone();
    }
    let rot = c.rotate % 4;
    let (w, h) = if rot % 2 == 1 { (f.h, f.w) } else { (f.w, f.h) };
    let gain = (1.0 + c.contrast / 100.0).max(0.0);
    let bias = c.brightness / 100.0 * 255.0;
    let mut lut = [0u8; 256];
    for (i, v) in lut.iter_mut().enumerate() {
        *v = ((i as f64 - 128.0) * gain + 128.0 + bias).round().clamp(0.0, 255.0) as u8;
    }
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            // where this pixel comes from in the camera's picture
            let (mut sx, sy) = match rot {
                1 => (y, f.h - 1 - x),
                2 => (f.w - 1 - x, f.h - 1 - y),
                3 => (f.w - 1 - y, x),
                _ => (x, y),
            };
            if c.mirror {
                sx = f.w - 1 - sx;
            }
            let (o, i) = ((y * w + x) * 3, (sy * f.w + sx) * 3);
            for k in 0..3 {
                out[o + k] = lut[f.rgb[i + k] as usize];
            }
        }
    }
    Frame { w, h, rgb: Arc::new(out), seq: f.seq }
}

fn sample(f: &Frame, u: f64, v: f64) -> Option<[u8; 3]> {
    // pixel centres are at +0.5; the outer half pixel takes the edge pixel
    if u < 0.0 || v < 0.0 || u > f.w as f64 || v > f.h as f64 {
        return None;
    }
    let (u, v) = ((u - 0.5).clamp(0.0, (f.w - 1) as f64), (v - 0.5).clamp(0.0, (f.h - 1) as f64));
    let (x0, y0) = (u.floor() as usize, v.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(f.w - 1), (y0 + 1).min(f.h - 1));
    let (fx, fy) = (u - x0 as f64, v - y0 as f64);
    let mut o = [0u8; 3];
    for (c, oc) in o.iter_mut().enumerate() {
        let g = |xx: usize, yy: usize| f.rgb[(yy * f.w + xx) * 3 + c] as f64;
        let top = g(x0, y0) * (1.0 - fx) + g(x1, y0) * fx;
        let bot = g(x0, y1) * (1.0 - fx) + g(x1, y1) * fx;
        *oc = (top * (1.0 - fy) + bot * fy).round() as u8;
    }
    Some(o)
}

/// The lens-corrected picture (for the calibration and alignment windows).
pub fn undistorted(f: &Frame, lens: &Lens) -> Frame {
    let (k1, k2) = lens.coeffs();
    if k1 == 0.0 && k2 == 0.0 {
        return f.clone();
    }
    let (w, h) = (f.w as f64, f.h as f64);
    let mut out = vec![0u8; f.w * f.h * 3];
    for y in 0..f.h {
        for x in 0..f.w {
            let p = lens.distort([x as f64 + 0.5, y as f64 + 0.5], w, h);
            if let Some(c) = sample(f, p[0], p[1]) {
                out[(y * f.w + x) * 3..(y * f.w + x) * 3 + 3].copy_from_slice(&c);
            }
        }
    }
    Frame { w: f.w, h: f.h, rgb: Arc::new(out), seq: f.seq }
}

/// An overlay: RGBA pixels covering the bed (0,0)-(bed), the top row at the bed's top, `k` pixels
/// per mm; clear where no camera has seen.
pub struct Overlay {
    pub w: usize,
    pub h: usize,
    pub k: f64,
    pub rgba: Vec<u8>,
    pub bed: [f64; 2],
    pub tex: Option<egui::TextureHandle>,
    /// the pixels changed since the texture was made
    pub dirty: bool,
}

impl Overlay {
    pub fn new(bed_w: f64, bed_h: f64, frame_px: usize) -> Self {
        let long = bed_w.max(bed_h).max(1.0);
        let k = ((frame_px as f64 * 1.5).min(OVERLAY_MAX_PX as f64) / long).min(OVERLAY_MAX_DPM).max(0.2);
        let (w, h) = ((bed_w * k).round().max(1.0) as usize, (bed_h * k).round().max(1.0) as usize);
        Overlay { w, h, k, rgba: vec![0; w * h * 4], bed: [bed_w, bed_h], tex: None, dirty: true }
    }

    /// The pixel at a bed point (None outside, or where nothing was seen).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn at(&self, p: [f64; 2]) -> Option<[u8; 3]> {
        let (x, y) = (p[0] * self.k, (self.bed[1] - p[1]) * self.k);
        if x < 0.0 || y < 0.0 || x >= self.w as f64 || y >= self.h as f64 {
            return None;
        }
        let o = (y as usize * self.w + x as usize) * 4;
        (self.rgba[o + 3] > 0).then(|| [self.rgba[o], self.rgba[o + 1], self.rgba[o + 2]])
    }
}

/// The map from bed points to corrected-picture pixels for a camera, the head at `head` (design
/// mm) for a head camera.
pub fn bed_to_picture(c: &CameraConf, fw: usize, fh: usize, head: Option<[f64; 2]>, bed: [f64; 2]) -> Option<impl Fn([f64; 2]) -> [f64; 2]> {
    let al = c.alignment.as_ref()?;
    let img_px: Vec<[f64; 2]> = al.img.iter().map(|p| [p[0] * fw as f64, p[1] * fh as f64]).collect();
    let h = homography(&al.bed, &img_px)?;
    let shift = match (c.mount, al.head_ref, head) {
        (Mount::Head, Some(r), Some(hp)) => [hp[0] - r[0], hp[1] - r[1]],
        _ => [0.0, 0.0],
    };
    let a = c.adjust;
    let (cx, cy) = (bed[0] / 2.0, bed[1] / 2.0);
    let (sw, sh) = ((a.width_pct / 100.0).max(0.01), (a.height_pct / 100.0).max(0.01));
    Some(move |b: [f64; 2]| {
        let p = [cx + (b[0] - a.shift_x - cx) / sw - shift[0], cy + (b[1] - a.shift_y - cy) / sh - shift[1]];
        apply(&h, p)
    })
}

/// Lay a picture on the overlay where the camera sees.
pub fn lay(o: &mut Overlay, f: &Frame, c: &CameraConf, head: Option<[f64; 2]>) -> bool {
    let lens = c.lens.unwrap_or_default();
    let Some(map) = bed_to_picture(c, f.w, f.h, head, o.bed) else { return false };
    let (fw, fh) = (f.w as f64, f.h as f64);
    // Impostazioni › Fotocamera › Immagine di sovrapposizione predefinita
    let bw = crate::prefs::with(|p| p.camera_overlay_bw);
    for y in 0..o.h {
        let by = o.bed[1] - (y as f64 + 0.5) / o.k;
        for x in 0..o.w {
            let bx = (x as f64 + 0.5) / o.k;
            let q = map([bx, by]);
            if !(q[0].is_finite() && q[1].is_finite()) || q[0] < -1.0 || q[1] < -1.0 || q[0] > fw + 1.0 || q[1] > fh + 1.0 {
                continue;
            }
            let r = lens.distort(q, fw, fh);
            if let Some(mut px) = sample(f, r[0], r[1]) {
                if bw {
                    let l = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32).round() as u8;
                    px = [l, l, l];
                }
                let i = (y * o.w + x) * 4;
                o.rgba[i..i + 3].copy_from_slice(&px);
                o.rgba[i + 3] = 255;
            }
        }
    }
    o.dirty = true;
    true
}

/// A head camera's view: its size on the bed (mm) and where its centre is from the head (mm).
pub fn head_view(c: &CameraConf, fw: usize, fh: usize) -> Option<([f64; 2], [f64; 2])> {
    let al = c.alignment.as_ref()?;
    let r = al.head_ref?;
    let img_px: Vec<[f64; 2]> = al.img.iter().map(|p| [p[0] * fw as f64, p[1] * fh as f64]).collect();
    let h = homography(&img_px, &al.bed)?;
    let corners: Vec<[f64; 2]> = [[0.0, 0.0], [fw as f64, 0.0], [fw as f64, fh as f64], [0.0, fh as f64]].iter().map(|p| apply(&h, *p)).collect();
    let (x0, x1) = (corners.iter().map(|p| p[0]).fold(f64::MAX, f64::min), corners.iter().map(|p| p[0]).fold(f64::MIN, f64::max));
    let (y0, y1) = (corners.iter().map(|p| p[1]).fold(f64::MAX, f64::min), corners.iter().map(|p| p[1]).fold(f64::MIN, f64::max));
    let centre = apply(&h, [fw as f64 / 2.0, fh as f64 / 2.0]);
    Some(([x1 - x0, y1 - y0], [centre[0] - r[0], centre[1] - r[1]]))
}

/// The head positions that cover a box with a head camera's view (rows, the overlap kept).
pub fn cover(b: &BBox, view: [f64; 2], offset: [f64; 2]) -> Vec<[f64; 2]> {
    let step = |s: f64| (s * (1.0 - HEAD_OVERLAP)).max(1.0);
    let (sx, sy) = (step(view[0]), step(view[1]));
    let nx = (((b.max[0] - b.min[0]) / sx).ceil() as usize).max(1);
    let ny = (((b.max[1] - b.min[1]) / sy).ceil() as usize).max(1);
    let mut v = Vec::new();
    for j in 0..ny {
        let row: Vec<usize> = if j % 2 == 0 { (0..nx).collect() } else { (0..nx).rev().collect() };
        for i in row {
            let cx = b.min[0] + (i as f64 + 0.5) * (b.max[0] - b.min[0]) / nx as f64;
            let cy = b.max[1] - (j as f64 + 0.5) * (b.max[1] - b.min[1]) / ny as f64;
            v.push([cx - offset[0], cy - offset[1]]);
        }
    }
    v
}

// ------------------------------------------------------------------ capture

#[derive(Default)]
pub struct Shared {
    pub frame: Mutex<Option<Frame>>,
    pub error: Mutex<Option<String>>,
    /// the picture size and rate the camera gives (Info sorgente)
    pub info: Mutex<Option<String>>,
    pub stop: AtomicBool,
    pub seq: AtomicU64,
}

impl Shared {
    fn fail(&self, m: String, ctx: &egui::Context) {
        if let Ok(mut e) = self.error.lock() {
            *e = Some(m);
        }
        ctx.request_repaint();
    }
    fn put(&self, w: usize, h: usize, rgb: Vec<u8>, warm: &mut u32, ctx: &egui::Context) {
        if *warm > 0 {
            *warm -= 1;
            return;
        }
        let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut s) = self.frame.lock() {
            *s = Some(Frame { w, h, rgb: Arc::new(rgb), seq });
        }
        if let Ok(mut e) = self.error.lock() {
            *e = None;
        }
        ctx.request_repaint();
    }
}

/// The USB cameras the system lists (on macOS after asking for permission once).
pub fn list_usb() -> Vec<String> {
    if !nokhwa::nokhwa_check() {
        let (tx, rx) = std::sync::mpsc::channel();
        nokhwa::nokhwa_initialize(move |ok| {
            let _ = tx.send(ok);
        });
        let _ = rx.recv_timeout(std::time::Duration::from_secs(60));
    }
    nokhwa::query(nokhwa::utils::ApiBackend::Auto).map(|l| l.iter().map(|c| c.human_name()).collect()).unwrap_or_default()
}

pub fn start(c: &CameraConf, ctx: &egui::Context) -> Arc<Shared> {
    let shared = Arc::new(Shared::default());
    let (s, ctx, src, fps, warm) = (shared.clone(), ctx.clone(), c.source.clone(), c.fps, c.warmup);
    std::thread::spawn(move || match src {
        Source::Usb(name) => usb_loop(&name, fps, warm, &s, &ctx),
        Source::Network(url) => net_loop(&url, fps, warm, &s, &ctx),
    });
    shared
}

fn usb_loop(name: &str, fps: f64, mut warm: u32, s: &Shared, ctx: &egui::Context) {
    use nokhwa::pixel_format::RgbFormat;
    use nokhwa::utils::{ApiBackend, RequestedFormat, RequestedFormatType};
    if !nokhwa::nokhwa_check() {
        list_usb();
    }
    let list = match nokhwa::query(ApiBackend::Auto) {
        Ok(l) => l,
        Err(e) => return s.fail(e.to_string(), ctx),
    };
    let Some(info) = list.iter().find(|c| c.human_name() == name).or_else(|| list.first()).cloned() else {
        return s.fail(tr("Telecamera non trovata: è collegata?").into(), ctx);
    };
    let open = |t: RequestedFormatType| nokhwa::Camera::new(info.index().clone(), RequestedFormat::new::<RgbFormat>(t));
    let mut cam = match open(RequestedFormatType::AbsoluteHighestResolution).or_else(|_| open(RequestedFormatType::AbsoluteHighestFrameRate)) {
        Ok(c) => c,
        Err(e) => return s.fail(e.to_string(), ctx),
    };
    if let Err(e) = cam.open_stream() {
        return s.fail(e.to_string(), ctx);
    }
    let fmt = cam.camera_format();
    if let Ok(mut i) = s.info.lock() {
        *i = Some(format!("{} × {}, {} fps", fmt.width(), fmt.height(), fmt.frame_rate()));
    }
    let pause = std::time::Duration::from_secs_f64(1.0 / fps.clamp(0.2, 30.0));
    while !s.stop.load(Ordering::Relaxed) {
        match cam.frame().and_then(|b| b.decode_image::<RgbFormat>()) {
            Ok(img) => {
                let (w, h) = (img.width() as usize, img.height() as usize);
                s.put(w, h, img.into_raw(), &mut warm, ctx);
            }
            Err(e) => s.fail(e.to_string(), ctx),
        }
        std::thread::sleep(pause);
    }
    let _ = cam.stop_stream();
}

/// A network camera over plain http: an MJPEG stream (multipart/x-mixed-replace) is read as it
/// comes; any other answer is taken as one JPEG and asked for again at the frame rate.
fn net_loop(url: &str, fps: f64, mut warm: u32, s: &Shared, ctx: &egui::Context) {
    let pause = std::time::Duration::from_secs_f64(1.0 / fps.clamp(0.2, 30.0));
    let mut last = std::time::Instant::now() - pause;
    while !s.stop.load(Ordering::Relaxed) {
        match http_open(url) {
            Ok((mjpeg, mut body)) => {
                if mjpeg {
                    let mut buf: Vec<u8> = Vec::new();
                    let mut chunk = [0u8; 16384];
                    while !s.stop.load(Ordering::Relaxed) {
                        let n = match std::io::Read::read(&mut body, &mut chunk) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        buf.extend_from_slice(&chunk[..n]);
                        while let Some((a, b)) = jpeg_span(&buf) {
                            if last.elapsed() >= pause {
                                last = std::time::Instant::now();
                                match image::load_from_memory(&buf[a..b]) {
                                    Ok(img) => {
                                        let img = img.to_rgb8();
                                        let (w, h) = (img.width() as usize, img.height() as usize);
                                        if let Ok(mut i) = s.info.lock() {
                                            *i = Some(format!("{w} × {h}, MJPEG"));
                                        }
                                        s.put(w, h, img.into_raw(), &mut warm, ctx);
                                    }
                                    Err(e) => s.fail(e.to_string(), ctx),
                                }
                            }
                            buf.drain(..b);
                        }
                        if buf.len() > 8 << 20 {
                            buf.clear();
                        }
                    }
                } else {
                    let mut data = Vec::new();
                    let _ = std::io::Read::read_to_end(&mut body, &mut data);
                    match image::load_from_memory(&data) {
                        Ok(img) => {
                            let img = img.to_rgb8();
                            let (w, h) = (img.width() as usize, img.height() as usize);
                            if let Ok(mut i) = s.info.lock() {
                                *i = Some(format!("{w} × {h}, JPEG"));
                            }
                            s.put(w, h, img.into_raw(), &mut warm, ctx);
                        }
                        Err(e) => s.fail(e.to_string(), ctx),
                    }
                    std::thread::sleep(pause);
                }
            }
            Err(e) => {
                s.fail(e, ctx);
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        }
    }
}

/// Where the first whole JPEG in `b` starts and ends.
pub fn jpeg_span(b: &[u8]) -> Option<(usize, usize)> {
    let a = b.windows(2).position(|w| w == [0xFF, 0xD8])?;
    let e = b[a + 2..].windows(2).position(|w| w == [0xFF, 0xD9])? + a + 4;
    Some((a, e))
}

/// A GET over plain http: (is an MJPEG stream, the body).
fn http_open(url: &str) -> Result<(bool, Box<dyn std::io::Read + Send>), String> {
    use std::io::{BufRead, Write};
    let rest = url.strip_prefix("http://").ok_or_else(|| tr("Indirizzo non valido: deve iniziare con http:// (https e RTSP non sono supportati)").to_string())?;
    let (host_port, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (auth, host_port) = match host_port.rfind('@') {
        Some(i) => (Some(&host_port[..i]), &host_port[i + 1..]),
        None => (None, host_port),
    };
    let addr = if host_port.contains(':') { host_port.to_string() } else { format!("{host_port}:80") };
    let sock = std::net::ToSocketAddrs::to_socket_addrs(&addr).map_err(|e| e.to_string())?.next().ok_or_else(|| tr("Indirizzo non trovato").to_string())?;
    let t = std::time::Duration::from_millis(NET_TIMEOUT_MS);
    let mut s = std::net::TcpStream::connect_timeout(&sock, t).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(t)).ok();
    let mut req = format!("GET {path} HTTP/1.0\r\nHost: {host_port}\r\nUser-Agent: RayEtch\r\nAccept: */*\r\n");
    if let Some(a) = auth {
        req.push_str(&format!("Authorization: Basic {}\r\n", base64(a.as_bytes())));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut r = std::io::BufReader::new(s);
    let mut status = String::new();
    r.read_line(&mut status).map_err(|e| e.to_string())?;
    if !status.split_whitespace().nth(1).is_some_and(|c| c.starts_with('2')) {
        return Err(format!("HTTP: {}", status.trim()));
    }
    let mut mjpeg = false;
    loop {
        let mut l = String::new();
        if r.read_line(&mut l).map_err(|e| e.to_string())? == 0 || l.trim().is_empty() {
            break;
        }
        let low = l.to_ascii_lowercase();
        if low.starts_with("content-type:") && low.contains("multipart") {
            mjpeg = true;
        }
    }
    Ok((mjpeg, Box::new(r)))
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

// ------------------------------------------------------------------ the app's camera state

/// A run of head moves, each followed by a picture laid on the head overlay (Selezionata, Area di
/// lavoro, and Telecamera Stampa e taglia's search).
pub struct Plan {
    pub cam: u64,
    pub stops: Vec<[f64; 2]>,
    pub at: usize,
    pub phase: Phase,
    /// why the plan runs: plain capture, or a Stampa e taglia mark to look for after each stop
    pub purpose: PlanPurpose,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Send,
    Moving { since: f64 },
    Settle { seq: u64 },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PlanPurpose {
    Capture,
    Mark(usize),
}

#[derive(Default)]
pub struct CameraState {
    /// the laser the list below is for
    pub device: Option<String>,
    pub confs: Vec<CameraConf>,
    pub live: HashMap<u64, Arc<Shared>>,
    pub usb: Option<Arc<Mutex<Option<Vec<String>>>>>,
    /// one overlay per mount type (dall'alto, sulla testa)
    pub overlays: [Option<Overlay>; 2],
    pub overlay_on: [bool; 2],
    pub opacity: [f32; 2],
    /// pictures asked for: (camera, the frame after which to take one)
    pub pending: Vec<(u64, u64)>,
    pub plan: Option<Plan>,
    pub status: String,
    pub previews: HashMap<u64, (u64, egui::TextureHandle)>,
    pub ui: crate::camera_ui::CameraWindows,
    pub pnc: crate::camera_pnc::CamPnc,
    pub collapsed: HashMap<u64, bool>,
}

impl CameraState {
    pub fn latest(&self, id: u64) -> Option<Frame> {
        self.live.get(&id).and_then(|s| s.frame.lock().ok().and_then(|f| f.clone()))
    }
    pub fn error(&self, id: u64) -> Option<String> {
        self.live.get(&id).and_then(|s| s.error.lock().ok().and_then(|e| e.clone()))
    }
    pub fn info(&self, id: u64) -> Option<String> {
        self.live.get(&id).and_then(|s| s.info.lock().ok().and_then(|e| e.clone()))
    }
    pub fn conf(&self, id: u64) -> Option<&CameraConf> {
        self.confs.iter().find(|c| c.id == id)
    }
    pub fn conf_mut(&mut self, id: u64) -> Option<&mut CameraConf> {
        self.confs.iter_mut().find(|c| c.id == id)
    }
    pub fn streaming(&self, id: u64) -> bool {
        self.latest(id).is_some() && self.error(id).is_none()
    }

    pub fn scan_usb(&mut self, ctx: &egui::Context) {
        let list = Arc::new(Mutex::new(None));
        self.usb = Some(list.clone());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let found = list_usb();
            if let Ok(mut l) = list.lock() {
                *l = Some(found);
            }
            ctx.request_repaint();
        });
    }

    pub fn usb_names(&self) -> Option<Vec<String>> {
        self.usb.as_ref().and_then(|u| u.lock().ok().and_then(|l| l.clone()))
    }

    pub fn connect(&mut self, id: u64, ctx: &egui::Context) {
        self.disconnect(id);
        if let Some(c) = self.conf(id) {
            let s = start(c, ctx);
            self.live.insert(id, s);
        }
    }

    pub fn disconnect(&mut self, id: u64) {
        if let Some(s) = self.live.remove(&id) {
            s.stop.store(true, Ordering::Relaxed);
        }
        self.previews.remove(&id);
    }

    pub fn stop_all(&mut self) {
        let ids: Vec<u64> = self.live.keys().copied().collect();
        for id in ids {
            self.disconnect(id);
        }
    }

    /// Save this laser's cameras.
    pub fn save(&self) {
        let Some(dev) = &self.device else { return };
        let mut all = load_all();
        all.insert(dev.clone(), self.confs.clone());
        crate::i18n::save_json(CAMERAS_FILE, &all);
    }

    pub fn new_id(&self) -> u64 {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(1);
        t.max(self.confs.iter().map(|c| c.id + 1).max().unwrap_or(1))
    }

    /// Resolution of an overlay, pixels per mm (shown beside its switch).
    pub fn dpm(&self, mount: Mount) -> Option<f64> {
        self.overlays[mount.index()].as_ref().map(|o| o.k)
    }
}

impl Drop for CameraState {
    fn drop(&mut self) {
        self.stop_all();
    }
}

impl RayEtch {
    /// The cameras follow the laser chosen (the original keeps them per device).
    pub fn camera_sync_device(&mut self, ctx: &egui::Context) {
        let name = self.doc.device.name.clone();
        if self.camera.device.as_deref() == Some(name.as_str()) {
            return;
        }
        self.camera.stop_all();
        self.camera.overlays = [None, None];
        self.camera.confs = load_all().remove(&name).unwrap_or_default();
        self.camera.device = Some(name);
        self.camera.opacity = [1.0, 1.0];
        self.camera.overlay_on = [true, true];
        // cameras already set up connect when the panel is opened (never in a --screenshot check)
        if self.screenshot.is_none() {
            let ids: Vec<u64> = self.camera.confs.iter().map(|c| c.id).collect();
            for id in ids {
                self.camera.connect(id, ctx);
            }
        }
    }

    pub fn head_design(&self) -> Option<[f64; 2]> {
        self.head_pos.map(|h| crate::lasertools::machine_to_design(self, h))
    }

    /// Aggiorna sovrapposizione for one mount type: every included camera of that type takes a
    /// picture (an overhead update starts from a clear overlay).
    pub fn camera_update(&mut self, mount: Mount) {
        let ids: Vec<u64> = self.camera.confs.iter().filter(|c| c.mount == mount && c.include && c.alignment.is_some()).map(|c| c.id).collect();
        if ids.is_empty() {
            self.camera.status = tr("Nessuna telecamera allineata di questo tipo inclusa nella sovrapposizione").into();
            return;
        }
        if mount == Mount::Overhead {
            self.camera.overlays[0] = None;
        }
        for id in ids {
            self.camera_capture(id);
        }
    }

    /// One picture from a camera, laid when the next frame arrives.
    pub fn camera_capture(&mut self, id: u64) {
        if !self.camera.live.contains_key(&id) {
            self.camera.status = tr("La telecamera non è collegata").into();
            return;
        }
        if self.camera.conf(id).is_some_and(|c| c.alignment.is_none()) {
            self.camera.status = tr("Allinea prima la telecamera all'area di lavoro").into();
            return;
        }
        let seq = self.camera.latest(id).map(|f| f.seq).unwrap_or(0);
        self.camera.pending.retain(|p| p.0 != id);
        self.camera.pending.push((id, seq));
        self.camera.status = tr("Acquisizione in corso…").into();
    }

    fn camera_lay(&mut self, id: u64, f: &Frame, head: Option<[f64; 2]>) -> bool {
        let Some(c) = self.camera.conf(id).cloned() else { return false };
        let (w, h) = (self.doc.device.width, self.doc.device.height);
        let f = prepare(f, &c);
        let slot = &mut self.camera.overlays[c.mount.index()];
        if slot.as_ref().is_none_or(|o| o.bed != [w, h]) {
            *slot = Some(Overlay::new(w, h, f.w.max(f.h)));
        }
        let ok = lay(slot.as_mut().unwrap(), &f, &c, head);
        self.camera.overlay_on[c.mount.index()] = true;
        self.camera.status = if ok { tr("Sovrapposizione aggiornata").into() } else { tr("Allineamento non valido: ripeti l'allineamento").into() };
        ok
    }

    /// Each frame: lay the pictures asked for, run the head moves, keep the textures current.
    pub fn camera_tick(&mut self, ctx: &egui::Context) {
        self.camera_sync_device(ctx);
        let pending = std::mem::take(&mut self.camera.pending);
        for (id, after) in pending {
            match self.camera.latest(id) {
                Some(f) if f.seq > after => {
                    let head = self.head_design();
                    let head_cam = self.camera.conf(id).is_some_and(|c| c.mount == Mount::Head);
                    if head_cam && head.is_none() {
                        self.camera.status = tr("Posizione della testa sconosciuta: collega il laser").into();
                        continue;
                    }
                    self.camera_lay(id, &f, head);
                }
                _ if self.camera.live.contains_key(&id) => self.camera.pending.push((id, after)),
                _ => {}
            }
        }
        self.camera_plan_step(ctx);
        for o in self.camera.overlays.iter_mut().flatten() {
            if o.dirty || o.tex.is_none() {
                let img = egui::ColorImage::from_rgba_unmultiplied([o.w, o.h], &o.rgba);
                match &mut o.tex {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => o.tex = Some(ctx.load_texture("camera_overlay", img, egui::TextureOptions::LINEAR)),
                }
                o.dirty = false;
            }
        }
        if self.camera.plan.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Start a run of head moves with a head camera.
    pub fn camera_run_plan(&mut self, cam: u64, stops: Vec<[f64; 2]>, purpose: PlanPurpose) {
        if self.connected.is_none() {
            self.camera.status = tr("Collega prima il laser").into();
            return;
        }
        if stops.is_empty() {
            return;
        }
        self.camera.plan = Some(Plan { cam, stops, at: 0, phase: Phase::Send, purpose });
    }

    pub fn camera_stop_plan(&mut self) {
        if self.camera.plan.take().is_some() {
            self.camera.status = tr("Interrotto").into();
        }
    }

    fn camera_plan_step(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.camera.plan.as_ref() else { return };
        let (cam, at, phase, purpose) = (plan.cam, plan.at, plan.phase, plan.purpose);
        let Some(&target) = plan.stops.get(at) else {
            self.camera.plan = None;
            return;
        };
        let now = ctx.input(|i| i.time);
        match phase {
            Phase::Send => {
                // the head goes so that the camera sees the stop (design → the laser's coordinates)
                let m = crate::lasertools::machine_to_design(self, target);
                self.jog_to_laser_point(m);
                if let Some(p) = self.camera.plan.as_mut() {
                    p.phase = Phase::Moving { since: now };
                }
            }
            Phase::Moving { since } => {
                let here = self.head_design();
                let arrived = here.is_some_and(|h| (h[0] - target[0]).hypot(h[1] - target[1]) < ARRIVE_MM) && self.machine_state.eq_ignore_ascii_case("idle");
                if arrived {
                    let seq = self.camera.latest(cam).map(|f| f.seq).unwrap_or(0);
                    if let Some(p) = self.camera.plan.as_mut() {
                        p.phase = Phase::Settle { seq: seq + 1 };
                    }
                } else if now - since > MOVE_TIMEOUT_S {
                    self.camera.plan = None;
                    self.camera.status = tr("La testa non ha raggiunto la posizione").into();
                    if let PlanPurpose::Mark(i) = purpose {
                        self.cam_pnc_mark_failed(i);
                    }
                } else if ((now * 2.0) as i64) % 2 == 0 {
                    self.laser.send(crate::laser::Cmd::Realtime(b'?'));
                }
            }
            Phase::Settle { seq } => {
                // a frame taken after the head stopped
                if let Some(f) = self.camera.latest(cam).filter(|f| f.seq > seq) {
                    let head = self.head_design();
                    self.camera_lay(cam, &f, head);
                    let next = at + 1;
                    let done = self.camera.plan.as_ref().is_some_and(|p| next >= p.stops.len());
                    if let Some(p) = self.camera.plan.as_mut() {
                        p.at = next;
                        p.phase = Phase::Send;
                    }
                    if let PlanPurpose::Mark(i) = purpose {
                        self.camera.plan = None;
                        self.cam_pnc_look(i);
                    } else if done {
                        self.camera.plan = None;
                        self.camera.status = tr("Sovrapposizione aggiornata").into();
                    }
                }
            }
        }
    }

    /// The head camera to use (the first included one that is aligned).
    pub fn head_camera(&self) -> Option<u64> {
        self.camera.confs.iter().find(|c| c.mount == Mount::Head && c.include && c.alignment.as_ref().is_some_and(|a| a.head_ref.is_some())).map(|c| c.id)
    }

    /// Singola / Selezionata / Area di lavoro with a head camera.
    pub fn camera_head_capture(&mut self, what: &str) {
        let Some(id) = self.head_camera() else {
            self.camera.status = tr("Allinea prima la telecamera sulla testa").into();
            return;
        };
        if what == "single" {
            self.camera_capture(id);
            return;
        }
        let Some(f) = self.camera.latest(id) else {
            self.camera.status = tr("La telecamera non è collegata").into();
            return;
        };
        let Some(c) = self.camera.conf(id).cloned() else { return };
        let f = prepare(&f, &c);
        let Some((view, off)) = head_view(&c, f.w, f.h) else { return };
        let b = if what == "selected" {
            let b = self.doc.bbox_of(&self.selection);
            if !b.is_valid() {
                self.camera.status = tr("Seleziona almeno una forma").into();
                return;
            }
            b
        } else {
            let mut b = BBox::empty();
            b.add([0.0, 0.0]);
            b.add([self.doc.device.width, self.doc.device.height]);
            b
        };
        let stops = cover(&b, view, off);
        self.camera_run_plan(id, stops, PlanPurpose::Capture);
    }

    /// Traccia: the overlay into the design as a picture covering the bed, then Traccia immagine.
    pub fn camera_trace(&mut self, mount: Mount) {
        let Some(o) = &self.camera.overlays[mount.index()] else {
            self.camera.status = tr("Aggiorna prima la sovrapposizione").into();
            return;
        };
        let gray: Vec<u8> = o.rgba.chunks(4).map(|p| if p[3] == 0 { 255 } else { ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8 }).collect();
        let (bw, bh) = (o.bed[0], o.bed[1]);
        let s = Shape::new(0, Geometry::Image { w: bw, h: bh, px_w: o.w as u32, px_h: o.h as u32, gray }, self.current_layer, bw / 2.0, bh / 2.0);
        self.checkpoint_now();
        let id = self.doc.add_shape(s);
        self.selection = vec![id];
        self.dirty = true;
        self.open_trace();
    }

    /// Salva acquisizione sfondo: the overlay as laid on the bed, to a PNG file.
    pub fn camera_save_background(&mut self, mount: Mount) {
        let Some(o) = &self.camera.overlays[mount.index()] else {
            self.camera.status = tr("Aggiorna prima la sovrapposizione").into();
            return;
        };
        let Some(path) = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name("camera.png").save_file() else { return };
        let saved = image::RgbaImage::from_raw(o.w as u32, o.h as u32, o.rgba.clone()).map(|i| i.save(&path));
        self.camera.status = match saved {
            Some(Ok(())) => crate::i18n::trf("Salvato {}", &[&path.display().to_string()]),
            Some(Err(e)) => e.to_string(),
            None => tr("Salvataggio non riuscito").into(),
        };
    }

    /// Cattura immagine: the camera's picture into the design (corrected for the lens, or as it
    /// comes), at the picture's own size over the bed's middle.
    pub fn camera_insert_picture(&mut self, id: u64, corrected: bool) {
        let (Some(f), Some(c)) = (self.camera.latest(id), self.camera.conf(id).cloned()) else {
            self.camera.status = tr("La telecamera non è collegata").into();
            return;
        };
        let mut f = prepare(&f, &c);
        if corrected && let Some(l) = c.lens {
            f = undistorted(&f, &l);
        }
        let gray: Vec<u8> = f.rgb.chunks(3).map(|p| ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8).collect();
        let (bw, bh) = (self.doc.device.width, self.doc.device.height);
        let k = (bw / f.w as f64).min(bh / f.h as f64);
        let s = Shape::new(0, Geometry::Image { w: f.w as f64 * k, h: f.h as f64 * k, px_w: f.w as u32, px_h: f.h as u32, gray }, self.current_layer, bw / 2.0, bh / 2.0);
        self.checkpoint_now();
        let id = self.doc.add_shape(s);
        self.selection = vec![id];
        self.dirty = true;
    }
}

// ------------------------------------------------------------------ canvas

/// The overlays under the design (after the grid, before the shapes): dall'alto first, the head
/// camera's on top.
pub fn draw_overlays(app: &RayEtch, painter: &egui::Painter, ws: egui::Rect) {
    for m in [Mount::Overhead, Mount::Head] {
        let i = m.index();
        if !app.camera.overlay_on[i] {
            continue;
        }
        if let Some(o) = &app.camera.overlays[i]
            && let Some(t) = &o.tex
        {
            let a = (app.camera.opacity[i].clamp(OPACITY_MIN, 1.0) * 255.0).round() as u8;
            painter.image(t.id(), ws, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::from_white_alpha(a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homography_maps_points_and_refuses_lines() {
        let from = [[0.0, 0.0], [100.0, 0.0], [100.0, 50.0], [0.0, 50.0]];
        let to = [[10.0, 5.0], [90.0, 8.0], [95.0, 70.0], [3.0, 60.0]];
        let h = homography(&from, &to).unwrap();
        for k in 0..4 {
            let p = apply(&h, from[k]);
            assert!((p[0] - to[k][0]).abs() < 1e-6 && (p[1] - to[k][1]).abs() < 1e-6, "{p:?}");
        }
        assert!(homography(&from, &[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [3.0, 7.0]]).is_none());
        // nine points of an exact map: least squares finds it again
        let nine: Vec<[f64; 2]> = (0..9).map(|i| [(i % 3) as f64 * 50.0, (i / 3) as f64 * 25.0]).collect();
        let mapped: Vec<[f64; 2]> = nine.iter().map(|p| apply(&h, *p)).collect();
        let h2 = homography(&nine, &mapped).unwrap();
        for (p, q) in nine.iter().zip(&mapped) {
            let r = apply(&h2, *p);
            assert!((r[0] - q[0]).abs() < 1e-6 && (r[1] - q[1]).abs() < 1e-6);
        }
    }

    #[test]
    fn lens_round_trips_and_plumb_line_finds_it() {
        let lens = Lens { model: LensModel::Simple, k1: -0.2, k2: 0.0 };
        let (w, h) = (640.0, 480.0);
        let p = [100.0, 80.0];
        let q = lens.undistort(lens.distort(p, w, h), w, h);
        assert!((q[0] - p[0]).abs() < 1e-6 && (q[1] - p[1]).abs() < 1e-6);
        // straight lines bent by the lens, then the bend found from them
        let lines: Vec<Vec<[f64; 2]>> = [60.0, 240.0, 420.0]
            .iter()
            .map(|&y| (0..9).map(|i| lens.distort([40.0 + i as f64 * 70.0, y], w, h)).collect())
            .chain([80.0, 560.0].iter().map(|&x| (0..7).map(|i| lens.distort([x, 30.0 + i as f64 * 70.0], w, h)).collect()))
            .collect();
        let (found, err) = fit_lens(&lines, w, h, LensModel::Simple);
        assert!((found.k1 - lens.k1).abs() < 0.01, "{found:?}");
        assert!(err < 0.2);
    }

    #[test]
    fn a_picture_is_laid_on_the_bed() {
        // a 4×2 picture, left half black, right half white, aligned to a 200×100 bed
        let mut rgb = Vec::new();
        for _y in 0..2 {
            for x in 0..4 {
                let v = if x < 2 { 0 } else { 255 };
                rgb.extend([v, v, v]);
            }
        }
        let f = Frame { w: 4, h: 2, rgb: Arc::new(rgb), seq: 1 };
        let c = CameraConf {
            alignment: Some(Alignment { img: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], bed: vec![[0.0, 100.0], [200.0, 100.0], [200.0, 0.0], [0.0, 0.0]], ..Default::default() }),
            ..Default::default()
        };
        let mut o = Overlay::new(200.0, 100.0, 400);
        assert!(lay(&mut o, &f, &c, None));
        assert!(o.at([20.0, 50.0]).unwrap()[0] < 40 && o.at([180.0, 50.0]).unwrap()[0] > 215);
    }

    #[test]
    fn head_cover_and_jpeg_frames() {
        let mut b = BBox::empty();
        b.add([0.0, 0.0]);
        b.add([100.0, 40.0]);
        let stops = cover(&b, [30.0, 20.0], [5.0, 0.0]);
        assert_eq!(stops.len(), 5 * 3);
        assert!(stops.iter().all(|p| p[0] >= -5.0 && p[0] <= 95.0));
        let data = [1, 2, 0xFF, 0xD8, 9, 9, 0xFF, 0xD9, 7];
        assert_eq!(jpeg_span(&data), Some((2, 8)));
        assert_eq!(base64(b"user:pass"), "dXNlcjpwYXNz");
    }
}
