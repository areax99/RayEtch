//! "Esporta" (File menu, ⌥X): the drawing as SVG, DXF or Adobe Illustrator, each DXF and AI in a
//! modern and a legacy flavour (the person asked for both). The original reads DXF AC1009 (R12)
//! and AC1021 files; RayEtch writes:
//! - DXF moderno: AutoCAD 2000 (AC1015), LWPOLYLINE entities, with the tables, blocks and objects
//!   that version needs (layers coloured like the cut layers, millimetres);
//! - DXF legacy: R12 (AC1009), POLYLINE/VERTEX/SEQEND, with a layer table, for old CAD and cutters;
//! - AI moderno: a PDF-compatible .ai (how Illustrator saves since version 9), one page as big as
//!   the work area, each cut layer in its colour;
//! - AI legacy: the PostScript-based Illustrator 3 format (m/L/s/S operators, CMYK strokes).
//!
//! Pictures are left out, as in the SVG export: these formats carry the outlines.

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use crate::model::{Document, Geometry, PALETTE, Polyline, layer_name};
use eframe::egui;
use std::fmt::Write as _;

/// The formats "Esporta" offers.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    Svg,
    DxfModern,
    DxfLegacy,
    AiModern,
    AiLegacy,
}

impl Format {
    pub const ALL: [Format; 5] = [Format::Svg, Format::DxfModern, Format::DxfLegacy, Format::AiModern, Format::AiLegacy];

    pub fn name(self) -> &'static str {
        match self {
            Format::Svg => tr("SVG"),
            Format::DxfModern => tr("DXF moderno (AutoCAD 2000 e successivi)"),
            Format::DxfLegacy => tr("DXF legacy (R12, per programmi e macchine vecchie)"),
            Format::AiModern => tr("AI moderno (Illustrator 9 e successivi, compatibile PDF)"),
            Format::AiLegacy => tr("AI legacy (Illustrator 3, PostScript)"),
        }
    }

    fn ext(self) -> &'static str {
        match self {
            Format::Svg => "svg",
            Format::DxfModern | Format::DxfLegacy => "dxf",
            Format::AiModern | Format::AiLegacy => "ai",
        }
    }
}

const PREFS: &str = "export_prefs.json";

/// The outlines to export: every shape but pictures, with its layer.
fn outlines(doc: &Document) -> Vec<(usize, Vec<Polyline>)> {
    doc.shapes
        .iter()
        .filter(|s| !matches!(s.geom, Geometry::Image { .. }))
        .map(|s| (s.layer, s.world_paths().into_iter().filter(|p| !p.pts.is_empty()).collect()))
        .collect()
}

fn colour(layer: usize) -> [u8; 3] {
    PALETTE[layer.min(PALETTE.len() - 1)]
}

/// The AutoCAD colour index nearest to an RGB colour (the first nine and greys: what every
/// DXF reader knows; black is index 7, drawn black on white and white on black).
fn aci(c: [u8; 3]) -> u8 {
    const T: [(u8, [u8; 3]); 10] = [
        (1, [255, 0, 0]),
        (2, [255, 255, 0]),
        (3, [0, 255, 0]),
        (4, [0, 255, 255]),
        (5, [0, 0, 255]),
        (6, [255, 0, 255]),
        (7, [0, 0, 0]),
        (8, [128, 128, 128]),
        (9, [192, 192, 192]),
        (30, [255, 127, 0]),
    ];
    let d = |a: [u8; 3]| (0..3).map(|i| (a[i] as i32 - c[i] as i32).pow(2)).sum::<i32>();
    T.iter().min_by_key(|(_, a)| d(*a)).map_or(7, |t| t.0)
}

/// The layers used, in order.
fn layers_used(o: &[(usize, Vec<Polyline>)]) -> Vec<usize> {
    let mut v: Vec<usize> = o.iter().map(|(l, _)| *l).collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn extents(o: &[(usize, Vec<Polyline>)]) -> ([f64; 2], [f64; 2]) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in o.iter().flat_map(|(_, ps)| ps.iter()).flat_map(|pl| pl.pts.iter()) {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    if lo[0] > hi[0] { ([0.0; 2], [0.0; 2]) } else { (lo, hi) }
}

// ---------------------------------------------------------------- DXF

/// Group code and value lines.
struct Dxf {
    s: String,
    next: u32,
}

impl Dxf {
    fn new() -> Self {
        Dxf { s: String::new(), next: 0x20 }
    }

    fn g(&mut self, code: i32, v: impl std::fmt::Display) {
        let _ = write!(self.s, "{code:>3}\n{v}\n");
    }

    fn handle(&mut self) -> String {
        let h = format!("{:X}", self.next);
        self.next += 1;
        h
    }
}

/// DXF legacy: R12 (AC1009), POLYLINE entities, a layer per cut layer.
pub fn dxf_legacy(doc: &Document) -> String {
    let o = outlines(doc);
    let (lo, hi) = extents(&o);
    let mut d = Dxf::new();
    d.g(0, "SECTION");
    d.g(2, "HEADER");
    d.g(9, "$ACADVER");
    d.g(1, "AC1009");
    d.g(9, "$EXTMIN");
    d.g(10, format!("{:.4}", lo[0]));
    d.g(20, format!("{:.4}", lo[1]));
    d.g(9, "$EXTMAX");
    d.g(10, format!("{:.4}", hi[0]));
    d.g(20, format!("{:.4}", hi[1]));
    // millimetres (read by newer programs; R12 itself has no units)
    d.g(9, "$INSUNITS");
    d.g(70, 4);
    d.g(0, "ENDSEC");
    d.g(0, "SECTION");
    d.g(2, "TABLES");
    d.g(0, "TABLE");
    d.g(2, "LTYPE");
    d.g(70, 1);
    d.g(0, "LTYPE");
    d.g(2, "CONTINUOUS");
    d.g(70, 0);
    d.g(3, "Solid line");
    d.g(72, 65);
    d.g(73, 0);
    d.g(40, "0.0");
    d.g(0, "ENDTAB");
    let used = layers_used(&o);
    d.g(0, "TABLE");
    d.g(2, "LAYER");
    d.g(70, used.len() + 1);
    for (name, col) in std::iter::once(("0".to_string(), 7)).chain(used.iter().map(|&l| (layer_name(l), aci(colour(l))))) {
        d.g(0, "LAYER");
        d.g(2, name);
        d.g(70, 0);
        d.g(62, col);
        d.g(6, "CONTINUOUS");
    }
    d.g(0, "ENDTAB");
    d.g(0, "ENDSEC");
    d.g(0, "SECTION");
    d.g(2, "ENTITIES");
    for (layer, paths) in &o {
        let name = layer_name(*layer);
        for pl in paths {
            d.g(0, "POLYLINE");
            d.g(8, &name);
            d.g(66, 1);
            d.g(10, "0.0");
            d.g(20, "0.0");
            d.g(30, "0.0");
            d.g(70, if pl.closed { 1 } else { 0 });
            for p in &pl.pts {
                d.g(0, "VERTEX");
                d.g(8, &name);
                d.g(10, format!("{:.4}", p[0]));
                d.g(20, format!("{:.4}", p[1]));
                d.g(30, "0.0");
            }
            d.g(0, "SEQEND");
            d.g(8, &name);
        }
    }
    d.g(0, "ENDSEC");
    d.g(0, "EOF");
    d.s
}

/// DXF moderno: AutoCAD 2000 (AC1015), LWPOLYLINE entities, with the tables, blocks and objects
/// (dictionaries, layouts, plot style placeholder) that version requires.
pub fn dxf_modern(doc: &Document) -> String {
    let o = outlines(doc);
    let (lo, hi) = extents(&o);
    let used = layers_used(&o);
    let mut d = Dxf::new();
    // every handle given out first, so tables can point at each other
    let [vport_t, vport, ltype_t, lt_block, lt_layer, lt_cont, layer_t, layer0, style_t, style, view_t, ucs_t, appid_t, appid, dim_t, dim, br_t, br_model, br_paper, blk_model, end_model, blk_paper, end_paper, root, groups, layouts, lay_model, lay_paper, plot_styles, normal] =
        std::array::from_fn::<String, 30, _>(|_| d.handle());
    let layer_h: Vec<String> = used.iter().map(|_| d.handle()).collect();
    let ent_h: Vec<String> = o.iter().flat_map(|(_, ps)| ps.iter()).map(|_| d.handle()).collect();
    let seed = format!("{:X}", d.next);
    let cx = (lo[0] + hi[0]) / 2.0;
    let cy = (lo[1] + hi[1]) / 2.0;
    let height = (hi[1] - lo[1]).max(1.0) * 1.1;

    d.g(0, "SECTION");
    d.g(2, "HEADER");
    d.g(9, "$ACADVER");
    d.g(1, "AC1015");
    d.g(9, "$HANDSEED");
    d.g(5, &seed);
    d.g(9, "$INSUNITS");
    d.g(70, 4);
    d.g(9, "$MEASUREMENT");
    d.g(70, 1);
    for (var, p) in [("$EXTMIN", lo), ("$EXTMAX", hi)] {
        d.g(9, var);
        d.g(10, format!("{:.4}", p[0]));
        d.g(20, format!("{:.4}", p[1]));
        d.g(30, "0.0");
    }
    d.g(0, "ENDSEC");

    d.g(0, "SECTION");
    d.g(2, "CLASSES");
    for (name, cpp) in [("ACDBDICTIONARYWDFLT", "AcDbDictionaryWithDefault"), ("ACDBPLACEHOLDER", "AcDbPlaceHolder"), ("LAYOUT", "AcDbLayout")] {
        d.g(0, "CLASS");
        d.g(1, name);
        d.g(2, cpp);
        d.g(3, "ObjectDBX Classes");
        d.g(90, 0);
        d.g(280, 0);
        d.g(281, 0);
    }
    d.g(0, "ENDSEC");

    d.g(0, "SECTION");
    d.g(2, "TABLES");
    let table = |d: &mut Dxf, name: &str, h: &str, n: usize| {
        d.g(0, "TABLE");
        d.g(2, name);
        d.g(5, h);
        d.g(330, 0);
        d.g(100, "AcDbSymbolTable");
        d.g(70, n);
    };
    let record = |d: &mut Dxf, kind: &str, h: &str, owner: &str, sub: &str, name: &str| {
        d.g(0, kind);
        d.g(5, h);
        d.g(330, owner);
        d.g(100, "AcDbSymbolTableRecord");
        d.g(100, sub);
        d.g(2, name);
        d.g(70, 0);
    };
    table(&mut d, "VPORT", &vport_t, 1);
    record(&mut d, "VPORT", &vport, &vport_t, "AcDbViewportTableRecord", "*ACTIVE");
    for (c, v) in [(10, 0.0), (20, 0.0), (11, 1.0), (21, 1.0), (12, cx), (22, cy), (13, 0.0), (23, 0.0), (14, 10.0), (24, 10.0), (15, 10.0), (25, 10.0), (16, 0.0), (26, 0.0), (36, 1.0), (17, 0.0), (27, 0.0), (37, 0.0), (40, height), (41, 1.5), (42, 50.0), (43, 0.0), (44, 0.0), (50, 0.0), (51, 0.0)] {
        d.g(c, format!("{v:.4}"));
    }
    for (c, v) in [(71, 0), (72, 100), (73, 1), (74, 3), (75, 0), (76, 0), (77, 0), (78, 0)] {
        d.g(c, v);
    }
    d.g(0, "ENDTAB");
    table(&mut d, "LTYPE", &ltype_t, 3);
    for (h, name, desc) in [(&lt_block, "ByBlock", ""), (&lt_layer, "ByLayer", ""), (&lt_cont, "Continuous", "Solid line")] {
        record(&mut d, "LTYPE", h, &ltype_t, "AcDbLinetypeTableRecord", name);
        d.g(3, desc);
        d.g(72, 65);
        d.g(73, 0);
        d.g(40, "0.0");
    }
    d.g(0, "ENDTAB");
    table(&mut d, "LAYER", &layer_t, used.len() + 1);
    let layer_rows: Vec<(String, String, u8)> = std::iter::once((layer0.clone(), "0".to_string(), 7)).chain(used.iter().zip(&layer_h).map(|(&l, h)| (h.clone(), layer_name(l), aci(colour(l))))).collect();
    for (h, name, col) in &layer_rows {
        record(&mut d, "LAYER", h, &layer_t, "AcDbLayerTableRecord", name);
        d.g(62, col);
        d.g(6, "Continuous");
        d.g(370, -3);
        d.g(390, &normal);
    }
    d.g(0, "ENDTAB");
    table(&mut d, "STYLE", &style_t, 1);
    record(&mut d, "STYLE", &style, &style_t, "AcDbTextStyleTableRecord", "Standard");
    d.g(40, "0.0");
    d.g(41, "1.0");
    d.g(50, "0.0");
    d.g(71, 0);
    d.g(42, "2.5");
    d.g(3, "txt");
    d.g(4, "");
    d.g(0, "ENDTAB");
    table(&mut d, "VIEW", &view_t, 0);
    d.g(0, "ENDTAB");
    table(&mut d, "UCS", &ucs_t, 0);
    d.g(0, "ENDTAB");
    table(&mut d, "APPID", &appid_t, 1);
    record(&mut d, "APPID", &appid, &appid_t, "AcDbRegAppTableRecord", "ACAD");
    d.g(0, "ENDTAB");
    // the dimension style table and records are told apart by their own codes
    d.g(0, "TABLE");
    d.g(2, "DIMSTYLE");
    d.g(5, &dim_t);
    d.g(330, 0);
    d.g(100, "AcDbSymbolTable");
    d.g(70, 1);
    d.g(100, "AcDbDimStyleTable");
    d.g(0, "DIMSTYLE");
    d.g(105, &dim);
    d.g(330, &dim_t);
    d.g(100, "AcDbSymbolTableRecord");
    d.g(100, "AcDbDimStyleTableRecord");
    d.g(2, "Standard");
    d.g(70, 0);
    d.g(0, "ENDTAB");
    table(&mut d, "BLOCK_RECORD", &br_t, 2);
    for (h, name, layout) in [(&br_model, "*Model_Space", &lay_model), (&br_paper, "*Paper_Space", &lay_paper)] {
        d.g(0, "BLOCK_RECORD");
        d.g(5, h);
        d.g(330, &br_t);
        d.g(100, "AcDbSymbolTableRecord");
        d.g(100, "AcDbBlockTableRecord");
        d.g(2, name);
        d.g(340, layout);
    }
    d.g(0, "ENDTAB");
    d.g(0, "ENDSEC");

    d.g(0, "SECTION");
    d.g(2, "BLOCKS");
    for (b, e, owner, name, paper) in [(&blk_model, &end_model, &br_model, "*Model_Space", false), (&blk_paper, &end_paper, &br_paper, "*Paper_Space", true)] {
        d.g(0, "BLOCK");
        d.g(5, b);
        d.g(330, owner);
        d.g(100, "AcDbEntity");
        if paper {
            d.g(67, 1);
        }
        d.g(8, "0");
        d.g(100, "AcDbBlockBegin");
        d.g(2, name);
        d.g(70, 0);
        d.g(10, "0.0");
        d.g(20, "0.0");
        d.g(30, "0.0");
        d.g(3, name);
        d.g(1, "");
        d.g(0, "ENDBLK");
        d.g(5, e);
        d.g(330, owner);
        d.g(100, "AcDbEntity");
        if paper {
            d.g(67, 1);
        }
        d.g(8, "0");
        d.g(100, "AcDbBlockEnd");
    }
    d.g(0, "ENDSEC");

    d.g(0, "SECTION");
    d.g(2, "ENTITIES");
    let mut hs = ent_h.iter();
    for (layer, paths) in &o {
        let name = layer_name(*layer);
        for pl in paths {
            d.g(0, "LWPOLYLINE");
            d.g(5, hs.next().expect("a handle per outline"));
            d.g(330, &br_model);
            d.g(100, "AcDbEntity");
            d.g(8, &name);
            d.g(100, "AcDbPolyline");
            d.g(90, pl.pts.len());
            d.g(70, if pl.closed { 1 } else { 0 });
            d.g(43, "0.0");
            for p in &pl.pts {
                d.g(10, format!("{:.4}", p[0]));
                d.g(20, format!("{:.4}", p[1]));
            }
        }
    }
    d.g(0, "ENDSEC");

    d.g(0, "SECTION");
    d.g(2, "OBJECTS");
    let dict = |d: &mut Dxf, h: &str, owner: &str, entries: &[(&str, &str)]| {
        d.g(0, "DICTIONARY");
        d.g(5, h);
        d.g(330, owner);
        d.g(100, "AcDbDictionary");
        d.g(281, 1);
        for (k, v) in entries {
            d.g(3, k);
            d.g(350, v);
        }
    };
    dict(&mut d, &root, "0", &[("ACAD_GROUP", &groups), ("ACAD_LAYOUT", &layouts), ("ACAD_PLOTSTYLENAME", &plot_styles)]);
    dict(&mut d, &groups, &root, &[]);
    dict(&mut d, &layouts, &root, &[("Layout1", &lay_paper), ("Model", &lay_model)]);
    d.g(0, "ACDBDICTIONARYWDFLT");
    d.g(5, &plot_styles);
    d.g(330, &root);
    d.g(100, "AcDbDictionary");
    d.g(281, 1);
    d.g(3, "Normal");
    d.g(350, &normal);
    d.g(100, "AcDbDictionaryWithDefault");
    d.g(340, &normal);
    d.g(0, "ACDBPLACEHOLDER");
    d.g(5, &normal);
    d.g(330, &plot_styles);
    for (h, name, model, tab, block) in [(&lay_model, "Model", true, 0, &br_model), (&lay_paper, "Layout1", false, 1, &br_paper)] {
        d.g(0, "LAYOUT");
        d.g(5, h);
        d.g(330, &layouts);
        d.g(100, "AcDbPlotSettings");
        d.g(1, "");
        d.g(4, "A4");
        d.g(6, "");
        for (c, v) in [(40, 7.5), (41, 20.0), (42, 7.5), (43, 20.0), (44, 297.0), (45, 210.0), (46, 0.0), (47, 0.0), (48, 0.0), (49, 0.0), (140, 0.0), (141, 0.0), (142, 1.0), (143, 1.0)] {
            d.g(c, format!("{v:.1}"));
        }
        d.g(70, if model { 1024 } else { 688 });
        d.g(72, 1);
        d.g(73, 0);
        d.g(74, 5);
        d.g(7, "");
        d.g(75, 16);
        d.g(147, "1.0");
        d.g(148, "0.0");
        d.g(149, "0.0");
        d.g(100, "AcDbLayout");
        d.g(1, name);
        d.g(70, 1);
        d.g(71, tab);
        for (c, v) in [(10, 0.0), (20, 0.0), (11, 297.0), (21, 210.0), (12, 0.0), (22, 0.0), (32, 0.0), (14, lo[0]), (24, lo[1]), (34, 0.0), (15, hi[0]), (25, hi[1]), (35, 0.0), (146, 0.0), (13, 0.0), (23, 0.0), (33, 0.0), (16, 1.0), (26, 0.0), (36, 0.0), (17, 0.0), (27, 1.0), (37, 0.0)] {
            d.g(c, format!("{v:.4}"));
        }
        d.g(76, 0);
        d.g(330, block);
    }
    d.g(0, "ENDSEC");
    d.g(0, "EOF");
    d.s
}

// ---------------------------------------------------------------- Adobe Illustrator

/// The drawing's strokes in PDF / PostScript points (1/72 inch), y up from the work area's
/// bottom: (layer colour, outlines).
fn strokes(doc: &Document) -> Vec<([u8; 3], Vec<Polyline>)> {
    let k = 72.0 / 25.4;
    outlines(doc)
        .into_iter()
        .map(|(l, ps)| (colour(l), ps.into_iter().map(|pl| Polyline { pts: pl.pts.iter().map(|p| [p[0] * k, p[1] * k]).collect(), closed: pl.closed }).collect()))
        .collect()
}

/// AI moderno: a PDF-compatible Illustrator file (Illustrator 9 and later save .ai this way and
/// open any PDF saved as .ai), one page as big as the work area, 0.1 mm lines.
pub fn ai_modern(doc: &Document) -> Vec<u8> {
    let k = 72.0 / 25.4;
    let (w, h) = (doc.device.width * k, doc.device.height * k);
    let mut c = format!("{:.3} w 1 J 1 j\n", 0.1 * k);
    for (col, paths) in strokes(doc) {
        let _ = writeln!(c, "{:.3} {:.3} {:.3} RG", col[0] as f64 / 255.0, col[1] as f64 / 255.0, col[2] as f64 / 255.0);
        for pl in paths {
            for (i, p) in pl.pts.iter().enumerate() {
                let _ = writeln!(c, "{:.3} {:.3} {}", p[0], p[1], if i == 0 { "m" } else { "l" });
            }
            c += if pl.closed { "h S\n" } else { "S\n" };
        }
    }
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.3} {h:.3}] /ArtBox [0 0 {w:.3} {h:.3}] /Contents 4 0 R >>"),
        format!("<< /Length {} >>\nstream\n{c}endstream", c.len()),
        "<< /Creator (RayEtch) /Producer (RayEtch) /Title (RayEtch drawing) >>".to_string(),
    ];
    let mut out = String::from("%PDF-1.4\n%\u{e2}\u{e3}\u{cf}\u{d3}\n");
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        let _ = write!(out, "{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let xref = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for o in offsets {
        let _ = write!(out, "{o:010} 00000 n \n");
    }
    let _ = write!(out, "trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
    out.into_bytes()
}

/// AI legacy: the Illustrator 3 file format (PostScript comments and the m/L/S/s operators,
/// strokes in CMYK), which old Illustrator versions, CorelDRAW and most cutters read.
pub fn ai_legacy(doc: &Document) -> String {
    let k = 72.0 / 25.4;
    let (w, h) = ((doc.device.width * k).ceil(), (doc.device.height * k).ceil());
    let mut s = String::new();
    let _ = write!(
        s,
        "%!PS-Adobe-2.0 EPSF-1.2\n%%Creator: RayEtch (Adobe Illustrator 3 format)\n%%Title: RayEtch drawing\n%%BoundingBox: 0 0 {w} {h}\n%%DocumentProcessColors: Cyan Magenta Yellow Black\n%%EndComments\n%%EndProlog\n%%BeginSetup\n%%EndSetup\n0 J 0 j {:.3} w 4 M []0 d\n",
        0.1 * k
    );
    for (col, paths) in strokes(doc) {
        // RGB to CMYK, black kept as pure black
        let (r, g, b) = (col[0] as f64 / 255.0, col[1] as f64 / 255.0, col[2] as f64 / 255.0);
        let kk = 1.0 - r.max(g).max(b);
        let cmy = |v: f64| if kk >= 1.0 { 0.0 } else { (1.0 - v - kk) / (1.0 - kk) };
        let _ = writeln!(s, "{:.3} {:.3} {:.3} {:.3} K", cmy(r), cmy(g), cmy(b), kk);
        for pl in paths {
            for (i, p) in pl.pts.iter().enumerate() {
                let _ = writeln!(s, "{:.3} {:.3} {}", p[0], p[1], if i == 0 { "m" } else { "L" });
            }
            s += if pl.closed { "s\n" } else { "S\n" };
        }
    }
    s += "%%PageTrailer\n%%Trailer\n%%EOF\n";
    s
}

// ---------------------------------------------------------------- the window

impl RayEtch {
    /// "Esporta" (⌥X): the window to choose the format.
    pub fn export_drawing(&mut self) {
        self.export_choice = Some(crate::i18n::load_json(PREFS).unwrap_or_default());
    }

    /// Write the drawing in `f` to a file the person picks.
    pub fn export_as(&mut self, f: Format) {
        if self.screenshot.is_none() {
            crate::i18n::save_json(PREFS, &f);
        }
        let ext = f.ext();
        let Some(p) = rfd::FileDialog::new().add_filter(ext.to_uppercase(), &[ext]).set_file_name(format!("design.{ext}")).save_file() else { return };
        let bytes = match f {
            Format::Svg => self.svg_text().into_bytes(),
            Format::DxfModern => dxf_modern(&self.doc).into_bytes(),
            Format::DxfLegacy => dxf_legacy(&self.doc).into_bytes(),
            Format::AiModern => ai_modern(&self.doc),
            Format::AiLegacy => ai_legacy(&self.doc).into_bytes(),
        };
        match std::fs::write(&p, bytes) {
            Ok(()) => self.status = trf("Esportato {}", &[&p.display()]),
            Err(e) => self.status = trf("Esportazione non riuscita: {}", &[&e]),
        }
    }
}

/// The "Esporta" window: the format, then the file.
pub fn window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut f) = app.export_choice else { return };
    let mut open = true;
    let mut cancel = false;
    let mut go = None;
    crate::theme::centered(ctx, "export", egui::Window::new(tr("Esporta")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.label(egui::RichText::new(tr("Formato")).strong());
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            for x in Format::ALL {
                ui.radio_value(&mut f, x, x.name());
            }
        });
        ui.label(
            egui::RichText::new(tr("Moderno: per i programmi di oggi. Legacy: per programmi e macchine vecchie che non leggono i formati recenti. Le immagini non vengono esportate."))
                .small()
                .color(crate::theme::p().text_dim),
        );
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("Esporta…")).clicked() {
                go = Some(f);
            }
            if ui.button(crate::i18n::cancel()).clicked() {
                cancel = true;
            }
        });
    });
    app.export_choice = if open && !cancel && go.is_none() { Some(f) } else { None };
    if let Some(f) = go {
        app.export_as(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Shape;

    fn doc() -> Document {
        let mut d = Document::default();
        d.add_shape(Shape::new(0, Geometry::Rect { w: 40.0, h: 20.0, radius: 0.0 }, 1, 50.0, 60.0));
        d.add_shape(Shape::new(0, Geometry::Ellipse { rx: 10.0, ry: 10.0 }, 2, 120.0, 80.0));
        d
    }

    /// Every format reads back into the same number of outlines, at the same size.
    #[test]
    fn exports_read_back() {
        let d = doc();
        let want: usize = outlines(&d).iter().map(|(_, p)| p.len()).sum();
        let check = |bytes: &[u8], ext: &str| {
            let pieces = if ext == "dxf" { crate::formats::vector::dxf(bytes) } else { crate::formats::pdf::import(bytes) }.unwrap_or_else(|e| panic!("{ext}: {e}"));
            let n: usize = pieces.iter().map(|p| p.paths.len()).sum();
            assert_eq!(n, want, "{ext}");
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for p in pieces.iter().flat_map(|p| p.paths.iter()).flat_map(|pl| pl.pts.iter()) {
                lo = [lo[0].min(p[0]), lo[1].min(p[1])];
                hi = [hi[0].max(p[0]), hi[1].max(p[1])];
            }
            // the rectangle (40 mm) to the circle's far side: 30 to 130 mm across
            assert!(((hi[0] - lo[0]) - 100.0).abs() < 0.5, "{ext}: {lo:?} {hi:?}");
        };
        check(dxf_modern(&d).as_bytes(), "dxf");
        check(dxf_legacy(&d).as_bytes(), "dxf");
        check(&ai_modern(&d), "ai");
        check(ai_legacy(&d).as_bytes(), "ai");
    }

    /// For checking with other programs: RAYETCH_EXPORT_DIR=folder writes the four samples there.
    #[test]
    #[ignore]
    fn write_samples() {
        let Some(dir) = std::env::var_os("RAYETCH_EXPORT_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let d = doc();
        std::fs::write(dir.join("modern.dxf"), dxf_modern(&d)).unwrap();
        std::fs::write(dir.join("legacy.dxf"), dxf_legacy(&d)).unwrap();
        std::fs::write(dir.join("modern.ai"), ai_modern(&d)).unwrap();
        std::fs::write(dir.join("legacy.ai"), ai_legacy(&d)).unwrap();
    }

    /// The modern DXF says AutoCAD 2000 and uses light polylines; the legacy one R12 polylines.
    #[test]
    fn dxf_versions() {
        let d = doc();
        let m = dxf_modern(&d);
        assert!(m.contains("AC1015") && m.contains("LWPOLYLINE") && !m.contains("\nVERTEX\n"));
        let l = dxf_legacy(&d);
        assert!(l.contains("AC1009") && l.contains("\nPOLYLINE\n") && l.contains("\nSEQEND\n") && !l.contains("LWPOLYLINE"));
    }
}
