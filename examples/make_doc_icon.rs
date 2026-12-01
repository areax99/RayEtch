//! Draws the icon of saved RayEtch projects (.rayetch files) the way macOS draws document icons:
//! a white page with rounded corners and a folded top-right corner, the app icon in the middle
//! and the file type ("RAYETCH") in grey under it.
//! Writes assets/document.png (1024×1024, for macOS and Linux) and assets/document.ico
//! (16…256 px, for Windows).
//!
//! Run from the app folder:  cargo run --example make_doc_icon

use image::{Rgba, RgbaImage, imageops::FilterType};

const N: u32 = 1024;

fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

fn over(bottom: [f32; 4], top: [f32; 4]) -> [f32; 4] {
    let a = top[3] + bottom[3] * (1.0 - top[3]);
    if a <= 0.0 {
        return [0.0; 4];
    }
    let c = |i: usize| (top[i] * top[3] + bottom[i] * bottom[3] * (1.0 - top[3])) / a;
    [c(0), c(1), c(2), a]
}

// The page: a portrait sheet with rounded corners, its top-right corner folded down.
const X0: f32 = 206.0;
const X1: f32 = 818.0;
const Y0: f32 = 70.0;
const Y1: f32 = 954.0;
const FOLD: f32 = 170.0;
const R: f32 = 44.0;

/// Inside the rounded sheet, before the corner is folded.
fn in_sheet(x: f32, y: f32) -> bool {
    if x < X0 || x > X1 || y < Y0 || y > Y1 {
        return false;
    }
    let cx = x.clamp(X0 + R, X1 - R);
    let cy = y.clamp(Y0 + R, Y1 - R);
    (x - cx).powi(2) + (y - cy).powi(2) <= R * R
}

/// Inside the page as it is seen: the sheet without the corner cut off by the fold.
fn in_page(x: f32, y: f32) -> bool {
    in_sheet(x, y) && (X1 - x) + (y - Y0) >= FOLD
}

/// Inside the folded flap: the cut-off corner turned down onto the page.
fn in_flap(x: f32, y: f32) -> bool {
    x <= X1 && y >= Y0 && (X1 - x) + (y - Y0) >= FOLD && x >= X1 - FOLD && y <= Y0 + FOLD
}

/// The file type written under the app icon, as filled outlines.
struct Label {
    polys: Vec<Vec<[f32; 2]>>,
}

impl Label {
    fn new(text: &str, cap: f32, centre_x: f32, baseline: f32) -> Label {
        let face = ttf_parser::Face::parse(epaint_default_fonts::UBUNTU_LIGHT, 0).expect("built-in font");
        let scale = cap / face.capital_height().unwrap_or(700) as f32;
        let tracking = cap * 0.08;
        let advance = |c: char| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).unwrap_or(0) as f32 * scale;
        let width: f32 = text.chars().map(advance).sum::<f32>() + tracking * (text.chars().count() as f32 - 1.0);
        let mut pen = centre_x - width / 2.0;
        let mut polys = Vec::new();
        for c in text.chars() {
            if let Some(g) = face.glyph_index(c) {
                let mut b = Outline { polys: Vec::new(), cur: Vec::new(), ox: pen, oy: baseline, s: scale, last: [0.0; 2] };
                face.outline_glyph(g, &mut b);
                b.close();
                polys.extend(b.polys);
            }
            pen += advance(c) + tracking;
        }
        Label { polys }
    }

    /// Inside a letter, or within `grow` of its edge (the font is light; this makes it medium).
    fn covers(&self, x: f32, y: f32, grow: f32) -> bool {
        let mut winding = 0;
        for p in &self.polys {
            for i in 0..p.len() {
                let a = p[i];
                let b = p[(i + 1) % p.len()];
                if (a[1] <= y) != (b[1] <= y) {
                    let t = (y - a[1]) / (b[1] - a[1]);
                    if x < a[0] + t * (b[0] - a[0]) {
                        winding += if b[1] > a[1] { 1 } else { -1 };
                    }
                }
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let len = dx * dx + dy * dy;
                let t = if len > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
                if (x - a[0] - t * dx).powi(2) + (y - a[1] - t * dy).powi(2) < grow * grow {
                    return true;
                }
            }
        }
        winding != 0
    }
}

struct Outline {
    polys: Vec<Vec<[f32; 2]>>,
    cur: Vec<[f32; 2]>,
    ox: f32,
    oy: f32,
    s: f32,
    last: [f32; 2],
}

impl Outline {
    fn pt(&self, x: f32, y: f32) -> [f32; 2] {
        [self.ox + x * self.s, self.oy - y * self.s]
    }
    fn close(&mut self) {
        if self.cur.len() > 2 {
            self.polys.push(std::mem::take(&mut self.cur));
        }
        self.cur.clear();
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.last = self.pt(x, y);
        self.cur.push(self.last);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.last = self.pt(x, y);
        self.cur.push(self.last);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (p0, p1, p2) = (self.last, self.pt(x1, y1), self.pt(x, y));
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let u = 1.0 - t;
            self.cur.push([u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0], u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1]]);
        }
        self.last = p2;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (p0, p1, p2, p3) = (self.last, self.pt(x1, y1), self.pt(x2, y2), self.pt(x, y));
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            let u = 1.0 - t;
            let f = |k: usize| u * u * u * p0[k] + 3.0 * u * u * t * p1[k] + 3.0 * u * t * t * p2[k] + t * t * t * p3[k];
            self.cur.push([f(0), f(1)]);
        }
        self.last = p3;
    }
    fn close(&mut self) {
        Outline::close(self);
    }
}

fn sample(x: f32, y: f32, label: &Label) -> [f32; 4] {
    let mut px = [0.0f32; 4];
    // soft shadow under the page
    for (d, a) in [(10.0, 0.05), (6.0, 0.07), (3.0, 0.10)] {
        if in_page(x, y - d) || in_flap(x, y - d) {
            px = over(px, [0.0, 0.0, 0.0, a]);
        }
    }
    if in_flap(x, y) {
        // the flap: light grey paper, a little darker toward the fold line
        let k = ((X1 - x) + (y - Y0) - FOLD).max(0.0) / FOLD;
        let mut c = mix([0.84, 0.85, 0.87, 1.0], [0.93, 0.93, 0.95, 1.0], k * 2.0);
        // thin edge along the two outer sides of the flap
        if x < X1 - FOLD + 4.0 || y > Y0 + FOLD - 4.0 {
            c = mix(c, [0.70, 0.71, 0.74, 1.0], 0.6);
        }
        return over(px, c);
    }
    if !in_page(x, y) {
        return px;
    }
    // white paper with a thin grey edge, and the fold's shadow on the page
    let mut c = [0.985, 0.985, 0.99, 1.0];
    let edge = !in_sheet(x - 4.0, y) || !in_sheet(x + 4.0, y) || !in_sheet(x, y - 4.0) || !in_sheet(x, y + 4.0);
    if edge {
        c = mix(c, [0.74, 0.75, 0.78, 1.0], 0.7);
    }
    // the flap's soft shadow on the page
    for (d, a) in [(14.0, 0.10), (8.0, 0.12), (4.0, 0.14)] {
        if in_flap(x + d * 0.4, y - d) {
            c = mix(c, [0.0, 0.0, 0.0, 1.0], a);
        }
    }
    px = over(px, c);
    // the file type in grey
    if y > 640.0 && y < 760.0 && label.covers(x, y, 2.2) {
        px = over(px, [0.62, 0.63, 0.66, 1.0]);
    }
    px
}

fn main() {
    let label = Label::new("RAYETCH", 64.0, 512.0, 735.0);
    let s = 4;
    let mut img = RgbaImage::new(N, N);
    for py in 0..N {
        for pxl in 0..N {
            let mut acc = [0.0f32; 4];
            for j in 0..s {
                for i in 0..s {
                    let c = sample(pxl as f32 + (i as f32 + 0.5) / s as f32, py as f32 + (j as f32 + 0.5) / s as f32, &label);
                    acc[0] += c[0] * c[3];
                    acc[1] += c[1] * c[3];
                    acc[2] += c[2] * c[3];
                    acc[3] += c[3];
                }
            }
            let n = (s * s) as f32;
            let a = acc[3] / n;
            let un = |v: f32| if a > 0.0 { (v / n / a * 255.0).round().clamp(0.0, 255.0) as u8 } else { 0 };
            img.put_pixel(pxl, py, Rgba([un(acc[0]), un(acc[1]), un(acc[2]), (a * 255.0).round() as u8]));
        }
    }

    // the app icon in the middle of the page (its rounded square, without the icon's margin)
    let app = image::open("assets/icon.png").expect("assets/icon.png").to_rgba8();
    let (m, w) = (100u32, 824u32);
    let square = image::imageops::crop_imm(&app, m, m, w, w).to_image();
    let size = 330u32;
    let small = image::imageops::resize(&square, size, size, FilterType::Lanczos3);
    // a soft shadow under it, then the icon
    let (ix, iy) = (512 - size as i64 / 2, 420 - size as i64 / 2);
    for (y, row) in small.rows().enumerate() {
        for (x, p) in row.enumerate() {
            for (dy, a) in [(8i64, 0.06f32), (4, 0.08)] {
                let (tx, ty) = (ix + x as i64, iy + y as i64 + dy);
                let b = img.get_pixel(tx as u32, ty as u32).0;
                let bot = [b[0] as f32 / 255.0, b[1] as f32 / 255.0, b[2] as f32 / 255.0, b[3] as f32 / 255.0];
                let o = over(bot, [0.0, 0.0, 0.0, a * p.0[3] as f32 / 255.0]);
                img.put_pixel(tx as u32, ty as u32, Rgba(o.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)));
            }
        }
    }
    image::imageops::overlay(&mut img, &small, ix, iy);

    std::fs::create_dir_all("assets").expect("assets folder");
    img.save("assets/document.png").expect("write assets/document.png");

    let frames: Vec<image::codecs::ico::IcoFrame> = [256u32, 128, 64, 48, 32, 16]
        .iter()
        .map(|&size| {
            let small = image::imageops::resize(&img, size, size, FilterType::Lanczos3);
            image::codecs::ico::IcoFrame::as_png(small.as_raw(), size, size, image::ExtendedColorType::Rgba8).expect("ico frame")
        })
        .collect();
    let file = std::fs::File::create("assets/document.ico").expect("create assets/document.ico");
    image::codecs::ico::IcoEncoder::new(file).encode_images(&frames).expect("write assets/document.ico");
    println!("Wrote assets/document.png (1024×1024) and assets/document.ico (16–256 px)");
}
