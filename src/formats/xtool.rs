//! xTool Creative Space projects (the person asked): `.xs` (a zip: project.json, canvases/<id>.json,
//! canvases/<id>/displays-N.json, vectors/svg/data-N.json, format "xcs-workspace-v2") and the older
//! `.xcs` (one JSON file: "canvas": [{ "displays": [...] }]).
//!
//! Each display is an object of the canvas with its layer colour ("layerColor"), its transform
//! (the six numbers of an SVG matrix, mm, y down) and its outline as SVG path data ("dPath",
//! inline or kept in the vector store under "vectorRef.vectorHash"). Rectangles and ellipses
//! without path data are drawn from their width and height. The displays become one SVG, read by
//! the SVG import (curves, colours to layers), one shape per display. Pictures and text without
//! outlines are left out and counted in the status.

use crate::i18n::{tr, trf};
use crate::model::Shape;
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Read;

/// The displays of every canvas and the vector store, from either kind of file.
fn displays(bytes: &[u8]) -> Result<(Vec<Value>, HashMap<String, String>), String> {
    let bad = |e: &dyn std::fmt::Display| trf("Progetto xTool non leggibile: {}", &[&e]);
    // the older .xcs: one JSON document
    let first = bytes.iter().find(|b| !b.is_ascii_whitespace()).copied();
    if first == Some(b'{') {
        let v: Value = serde_json::from_slice(bytes).map_err(|e| bad(&e))?;
        let mut out = Vec::new();
        for c in v.get("canvas").and_then(Value::as_array).into_iter().flatten() {
            out.extend(c.get("displays").and_then(Value::as_array).into_iter().flatten().cloned());
        }
        return Ok((out, HashMap::new()));
    }
    // .xs: a zip of JSON files
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(&e))?;
    let mut read = |name: &str| -> Result<Value, String> {
        let mut f = z.by_name(name).map_err(|e| bad(&e))?;
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|e| bad(&e))?;
        serde_json::from_str(&s).map_err(|e| bad(&e))
    };
    let names: Vec<String> = {
        let mut z2 = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(&e))?;
        (0..z2.len()).filter_map(|i| z2.by_index(i).ok().map(|f| f.name().to_string())).collect()
    };
    let mut out = Vec::new();
    let mut store = HashMap::new();
    for n in &names {
        if n.starts_with("canvases/") && n.contains("/displays-") && n.ends_with(".json") {
            let v = read(n)?;
            out.extend(v.get("displays").and_then(Value::as_array).into_iter().flatten().cloned());
        } else if n.starts_with("vectors/") && n.contains("/data-") && n.ends_with(".json") {
            let v = read(n)?;
            if let Some(e) = v.get("entries").and_then(Value::as_object) {
                for (k, d) in e {
                    if let Some(d) = d.as_str() {
                        store.insert(k.clone(), d.to_string());
                    }
                }
            }
        }
    }
    if out.is_empty() && !names.iter().any(|n| n.starts_with("canvases/")) {
        return Err(tr("Il file non sembra un progetto xTool.").into());
    }
    Ok((out, store))
}

fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The project as SVG text (mm), and how many displays were left out.
pub fn to_svg(bytes: &[u8]) -> Result<(String, usize), String> {
    let (list, store) = displays(bytes)?;
    let mut body = String::new();
    let mut skipped = 0;
    for d in &list {
        if d.get("visible").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let colour = d.get("layerColor").and_then(Value::as_str).unwrap_or("#000000");
        let colour = if colour.starts_with('#') { colour.to_string() } else { "#000000".to_string() };
        let m: Vec<f64> = d.get("transform").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
        let matrix = if m.len() == 6 { format!("matrix({},{},{},{},{},{})", m[0], m[1], m[2], m[3], m[4], m[5]) } else { String::new() };
        let path = d.get("dPath").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(str::to_string).or_else(|| {
            let h = d.get("vectorRef")?.get("vectorHash")?.as_str()?;
            store.get(h).cloned()
        });
        let kind = d.get("type").and_then(Value::as_str).unwrap_or("");
        let shape = match (path, kind) {
            (Some(p), _) => format!("<path d=\"{}\"", xml_escape(&p)),
            (None, "RECT") => format!("<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\"", num(d, "width"), num(d, "height")),
            (None, "CIRCLE" | "ELLIPSE") => {
                let (w, h) = (num(d, "width"), num(d, "height"));
                format!("<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"", w / 2.0, h / 2.0, w / 2.0, h / 2.0)
            }
            _ => {
                skipped += 1;
                continue;
            }
        };
        let _ = writeln!(body, "{shape} transform=\"{matrix}\" fill=\"none\" stroke=\"{colour}\"/>");
    }
    if body.is_empty() {
        return Err(tr("Il progetto xTool non contiene forme vettoriali da importare.").into());
    }
    // a page large enough for any canvas; the import places the drawing in the work area anyway
    let svg = format!(
        "<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"20000mm\" height=\"20000mm\" viewBox=\"-10000 -10000 20000 20000\">\n{body}</svg>\n"
    );
    Ok((svg, skipped))
}

/// Read an xTool project into shapes (one per display), with how many displays were left out.
pub fn import(bytes: &[u8]) -> Result<(Vec<Shape>, usize), String> {
    let (svg, skipped) = to_svg(bytes)?;
    let shapes = crate::import::import_svg(svg.as_bytes())?;
    Ok((shapes, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An .xcs with a path, a rectangle and a picture: two shapes, one left out, sizes in mm.
    #[test]
    fn xcs_displays() {
        let xcs = r##"{"canvas":[{"displays":[
            {"type":"PATH","layerColor":"#fe0002","transform":[1,0,0,1,10,20],"dPath":"M0,0 L50,0 L50,30 Z"},
            {"type":"RECT","layerColor":"#000000","transform":[1,0,0,1,100,20],"width":40,"height":10},
            {"type":"BITMAP","layerColor":"#000000","transform":[1,0,0,1,0,0]}
        ]}]}"##;
        let (shapes, skipped) = import(xcs.as_bytes()).unwrap();
        assert_eq!((shapes.len(), skipped), (2, 1));
        let b = shapes[0].bbox();
        assert!((b.w() - 50.0).abs() < 0.01 && (b.h() - 30.0).abs() < 0.01, "{:?}", (b.w(), b.h()));
        let r = shapes[1].bbox();
        assert!((r.w() - 40.0).abs() < 0.01 && (r.h() - 10.0).abs() < 0.01);
    }

    /// The person's own project, when RAYETCH_XS_SAMPLE names it: its five displays come in as
    /// their 425 parts (518 outlines, holes kept with their parts).
    #[test]
    #[ignore]
    fn person_sample() {
        let Some(p) = std::env::var_os("RAYETCH_XS_SAMPLE") else { return };
        let bytes = std::fs::read(p).unwrap();
        let (shapes, skipped) = import(&bytes).unwrap();
        let rings: usize = shapes.iter().map(|s| s.world_paths().len()).sum();
        eprintln!("xs: {} shapes, {} outlines, {} left out", shapes.len(), rings, skipped);
        assert_eq!((shapes.len(), rings), (425, 518));
    }
}
