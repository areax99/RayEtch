// On Windows, start as a window app (no extra black console window).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod adjustwin;
mod artlib;
mod tracewin;
mod app;
mod barcode;
mod ctxmenu;
mod barcode_dicts;
mod trim;
mod vartext;
mod editops;
mod filemenu;
mod toolsmenu;
mod organize;
mod lasertools;
mod camera;
mod camera_ui;
mod camera_pnc;
mod macros;
mod hotkeys;
mod bundles;
mod beginner;
mod filelist;
mod machine_tools;
mod optimize;
mod movepanel;
mod devicetypes;
mod galvo;
mod framing;
mod webtools;
mod webview;
mod windowmenu;
mod curves;
mod shapetools;
mod pages;
mod nesting;
mod export;
mod bugreport;
mod canvas;
mod combine;
mod device_ui;
mod devices;
mod fileicon;
mod formats;
mod gcode;
mod i18n;
mod i18n_zh;
mod imageproc;
mod icons;
mod import;
mod import_job;
mod material_lib;
mod measure;
mod laser;
mod lasertest;
mod lasertest_ui;
mod model;
mod preview;
mod offset;
mod panels;
mod prefs;
mod settings_ui;
mod sysmenu;
mod text;
mod theme;
mod update;
#[cfg(test)]
mod mechanics_check;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot = None;
    let mut open_file = None;
    // a web tool's own window (Strumenti Web), started by the main window
    if args.len() > 2 && args[1] == "--webtool" {
        webview::run(&args[2]);
        return Ok(());
    }
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            screenshot = Some(std::path::PathBuf::from(&args[i + 1]));
            i += 2;
            continue;
        }
        open_file = Some(std::path::PathBuf::from(&args[i]));
        i += 1;
    }
    if screenshot.is_none() {
        std::thread::spawn(fileicon::register);
        filemenu::backup_prefs();
    }
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("RayEtch")
        .with_inner_size([1440.0, 860.0])
        .with_min_inner_size([900.0, 600.0])
        .with_icon(app_icon());
    // No title bar, to give the space to the program (as the person asked): on macOS the
    // window's content runs up to the top edge and only the three window buttons stay, drawn
    // over the toolbar; elsewhere the system frame goes and RayEtch draws its own buttons.
    // Opens filling the screen's free area, as the person asked (the original does this when it was
    // maximised last time: Core_MainWindow::ShowEvent 0x10071d984 → showMaximized). Not in --screenshot
    // runs, which keep the fixed size above so checks compare alike.
    let viewport = if screenshot.is_none() { viewport.with_maximized(true) } else { viewport };
    #[cfg(target_os = "macos")]
    let viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
    let first = renderer();
    // Windows with OpenGL keeps the system frame: there a frameless window opened maximised
    // sits 7-8 pixels down and to the right (the invisible resize border), leaving a black band
    // at the top and left and the mouse off the buttons (GitHub issue #3, Intel HD 4600). With
    // DirectX 12, and on Linux, the window stays frameless with RayEtch's own buttons
    let system_frame = cfg!(windows) && first == eframe::Renderer::Glow;
    SYSTEM_FRAME.store(system_frame, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(target_os = "macos"))]
    let viewport = viewport.with_decorations(system_frame);
    let run = |renderer: eframe::Renderer, screenshot: Option<std::path::PathBuf>, open_file: Option<std::path::PathBuf>| {
        let options = eframe::NativeOptions { viewport: viewport.clone(), renderer, wgpu_options: wgpu_options(), ..Default::default() };
        eframe::run_native("RayEtch", options, Box::new(move |cc| Ok(Box::new(make_app(cc, screenshot, open_file)))))
    };
    match run(first, screenshot, open_file) {
        // wgpu couldn't start (no DirectX 12 at all): start again on OpenGL. A program may
        // open its window system only once, so the new start is a fresh copy of RayEtch.
        Err(e) if first == eframe::Renderer::Wgpu && std::env::var_os("RAYETCH_RENDERER").is_none() => {
            eprintln!("wgpu non disponibile ({e}): uso OpenGL");
            let exe = std::env::current_exe().map_err(|_| e)?;
            let _ = std::process::Command::new(exe).args(&args[1..]).env("RAYETCH_RENDERER", "opengl").spawn();
            Ok(())
        }
        r => r,
    }
}

/// How wgpu picks its graphics card. On Windows it uses DirectX 12 only: the person's 2011
/// HP Pavilion dv7 has OpenGL and Vulkan drivers that draw garbage (broken colours, torn
/// triangles, unreadable text) or freeze, and its card has no DirectX 12 driver, so Windows'
/// own DirectX 12 software drawing (WARP, "Microsoft Basic Render Driver") is taken instead:
/// slower, but always right. A real DirectX 12 card comes first. Elsewhere a real card only;
/// drawing on the processor is refused there, as the system's OpenGL is the better fallback.
fn wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuSetup, wgpu};
    // one frame queued, not two: what the mouse does shows a frame sooner. Felt most on slow
    // drawing (a virtual machine, the processor drawing for an old card), where a frame is long.
    let mut cfg = eframe::egui_wgpu::WgpuConfiguration::default().with_surface_config(eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY);
    if let WgpuSetup::CreateNew(ref mut new) = cfg.wgpu_setup {
        if cfg!(windows) {
            new.instance_descriptor.backends = wgpu::Backends::DX12;
        }
        new.native_adapter_selector = Some(std::sync::Arc::new(|adapters: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>| {
            let software = |a: &wgpu::Adapter| a.get_info().device_type == wgpu::DeviceType::Cpu || a.get_info().name.to_lowercase().contains("basic render");
            let rank = |a: &wgpu::Adapter| {
                if software(a) {
                    return 9;
                }
                match a.get_info().device_type {
                    wgpu::DeviceType::DiscreteGpu => 0,
                    wgpu::DeviceType::IntegratedGpu => 1,
                    wgpu::DeviceType::VirtualGpu => 2,
                    _ => 3,
                }
            };
            adapters
                .iter()
                .filter(|a| cfg!(windows) || !software(a))
                .filter(|a| surface.is_none_or(|s| a.is_surface_supported(s)))
                .min_by_key(|a| rank(a))
                .cloned()
                .ok_or_else(|| "nessuna scheda video adatta".to_string())
        }));
    }
    cfg
}

/// The window has the system's own frame and title bar (RayEtch's window buttons and drag area
/// are then left out).
pub static SYSTEM_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn system_frame() -> bool {
    SYSTEM_FRAME.load(std::sync::atomic::Ordering::Relaxed)
}

/// Which card draws the window, as the About page names it (a slow window in a virtual
/// machine is usually the processor drawing: "Microsoft Basic Render Driver" or "llvmpipe").
pub static GRAPHICS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn graphics_name(cc: &eframe::CreationContext<'_>) -> String {
    if let Some(rs) = cc.wgpu_render_state.as_ref() {
        let i = rs.adapter.get_info();
        return format!("{} ({:?}, {:?})", i.name, i.backend, i.device_type);
    }
    if let Some(gl) = cc.gl.as_ref() {
        use eframe::glow::HasContext;
        // SAFETY: plain string queries on the context eframe just made current
        let (r, v) = unsafe { (gl.get_parameter_string(eframe::glow::RENDERER), gl.get_parameter_string(eframe::glow::VERSION)) };
        return format!("{r} (OpenGL {v})");
    }
    String::new()
}

fn make_app(cc: &eframe::CreationContext<'_>, screenshot: Option<std::path::PathBuf>, open_file: Option<std::path::PathBuf>) -> app::RayEtch {
    let _ = GRAPHICS.set(graphics_name(cc));
    {
        {
            let mut a = app::RayEtch::new(cc, screenshot);
            // Windows drew with the processor (no DirectX 12 driver for the card, e.g. Intel HD
            // 4600): slow. The person is told how to try OpenGL (GitHub issue #3)
            if GRAPHICS.get().is_some_and(|g| g.to_lowercase().contains("basic render")) {
                a.status = i18n::tr("La grafica usa il processore ed è lenta: prova Impostazioni › Schermo › Motore grafico: OpenGL, poi riavvia.").into();
            }
            if let Some(p) = open_file {
                let lightburn = p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("lbrn") || e.eq_ignore_ascii_case("lbrn2"));
                if fileicon::is_project(&p) {
                    a.open_path_now(p);
                } else if lightburn {
                    // a LightBurn project opened from the Finder or "Apri con" opens as a project
                    a.open_lightburn(p);
                } else {
                    a.import_path(&p);
                }
            }
            // RAYETCH_OPEN=deselect (for testing): show the imported drawing unselected
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("deselect")) {
                a.selection.clear();
            }
            // RAYETCH_OPEN=movemenu (for testing): the Sposta button's menu open
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("movemenu")) {
                a.move_menu_open = true;
            }
            // RAYETCH_OPEN=exportwin (for testing): the Esporta window
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("exportwin")) {
                a.export_drawing();
            }
            // RAYETCH_OPEN=offset (for testing): open the Offset dialog on the imported drawing
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("offset")) {
                a.open_offset();
            }
            // RAYETCH_OPEN=interval / material / testpreview (for testing): the laser test windows
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("interval")) {
                a.open_interval_test();
            }
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("material")) {
                a.open_material_test();
                // material,mtpreset<n>: built-in preset n chosen in the list, as a click would
                if let Some(n) = std::env::var("RAYETCH_OPEN").ok().and_then(|v| v.split(',').find_map(|w| w.strip_prefix("mtpreset").and_then(|n| n.parse::<usize>().ok()))) {
                    if let Some(t) = a.material_test.as_mut() {
                        t.preset(n);
                    }
                    a.material_preset_sel = i18n::tr(["CO2 - Test di taglio", "CO2 - Test di incisione", "Diodo - Test di taglio", "Diodo - Test di incisione"][n.min(3)]).to_string();
                }
                // material,mtedit1: the cut-settings editor on the test's text setting
                if let Some(k) = std::env::var("RAYETCH_OPEN").ok().and_then(|v| v.split(',').find_map(|w| w.strip_prefix("mtedit").and_then(|n| n.parse::<usize>().ok()))) {
                    a.test_edit = Some(k);
                    a.editor_layer = Some(k);
                }
            }
            // RAYETCH_OPEN=itpreview (and itpreview,dither): the interval test's preview
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("itpreview")) {
                let mut t = lasertest::IntervalTest::default();
                t.dithered = std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("dither"));
                let d = t.build(&a.doc);
                a.preview_test(d);
            }
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("testpreview")) {
                let mut t = lasertest::MaterialTest::new(&a.doc.device);
                // testpreview,diodecut: the built-in "Diode - Cut test"
                if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("diodecut")) {
                    t.preset(2);
                }
                // testpreview,preset<n>: built-in preset n (0 CO2 cut, 1 CO2 engrave, 2 diode cut, 3 diode engrave)
                if let Some(n) = std::env::var("RAYETCH_OPEN").ok().and_then(|v| v.split(',').find_map(|w| w.strip_prefix("preset").and_then(|n| n.parse::<usize>().ok()))) {
                    t.preset(n);
                }
                let d = t.build(&a.doc);
                a.preview_test(d);
            }
            // RAYETCH_OPEN=barcode (for testing): a QR code made by a drag, its window open
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("barcode")) {
                a.tool = app::Tool::Barcode;
                barcode::create(&mut a, [100.0, 200.0], 60.0, 60.0);
                if let Some(d) = a.barcode_dialog.as_mut() {
                    d.spec.kind = barcode::DEFAULT_KIND;
                    d.spec.content = "https://example.com".into();
                    // barcode,aruco: ArUco MIP 36h11 marker number 7
                    if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("aruco")) {
                        d.spec.kind = barcode::KINDS.iter().position(|k| k.name == "ArUco MIP 36h11").unwrap_or(0);
                        d.spec.content = "7".into();
                    }
                    // barcode,serial: a Code 128 serial number, counter at 41, offset 1
                    if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("serial")) {
                        d.spec.kind = 12;
                        d.spec.content = "SN-0dddd".into();
                        d.spec.eval = vartext::EVAL_SERIAL;
                        d.spec.var_offset = 1;
                        a.doc.vars.current = 41;
                        vartext::set(&a.doc.vars);
                    }
                }
                // barcode,vartab: the Testo variabile tab
                if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("vartab")) {
                    a.right_tab = app::RightTab::VarText;
                }
                // barcode,closed: the code finished, its window shut
                if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("closed")) {
                    if let Some(d) = a.barcode_dialog.take() {
                        barcode::apply(&mut a, d.shape, &d.spec);
                    }
                }
            }
            // RAYETCH_OPEN=nodes (for testing): a rectangle and a circle, Modifica nodi on the rectangle
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("nodes")) {
                use model::{Geometry, Shape};
                let r = a.doc.add_shape(Shape::new(0, Geometry::Rect { w: 120.0, h: 80.0, radius: 0.0 }, 0, 120.0, 250.0));
                a.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: 50.0, ry: 50.0 }, 0, 300.0, 120.0));
                a.tool = app::Tool::Nodes;
                a.node_edit.shape = Some(r);
                a.selection = vec![r];
                // nodes,fillet / nodes,start: the corner or start-point tool instead
                if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("fillet")) {
                    a.tool = app::Tool::Fillet;
                    a.fillet_radius = 15.0;
                    // nodes,fillet,small: then rounded again at 5 mm (a scripted click comes after)
                    if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("small")) {
                        a.round_corner([180.0, 290.0], &canvas::Xf { origin: eframe::egui::pos2(0.0, 0.0), zoom: 2.0 }, 15.0);
                        a.fillet_radius = 5.0;
                    }
                }
                if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("start")) {
                    a.tool = app::Tool::StartPoint;
                }
            }
            // RAYETCH_OPEN=offsetpreview (for testing): two circles welded, on an Offset Fill layer, previewed
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("offsetpreview")) {
                use model::{Geometry, Shape};
                a.doc.layers[0].mode = model::CutMode::OffsetFill;
                let c1 = a.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: 50.0, ry: 50.0 }, 0, 170.0, 200.0));
                let c2 = a.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: 50.0, ry: 50.0 }, 0, 240.0, 200.0));
                // the person's case: the two circles welded into one path ("unisci forme")
                a.selection = vec![c1, c2];
                a.weld();
                let t = std::time::Instant::now();
                a.open_preview();
                eprintln!("PREVIEW open {:?}", t.elapsed());
            }
            // RAYETCH_OPEN=letters (for testing): a word split into letters, the second one moved up
            // and turned; letters,before: the word selected, before splitting
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("letters")) {
                a.new_text = "Boa".into();
                a.text_size = 60.0;
                let t = a.make_text_shape([200.0, 250.0]);
                a.selection = vec![t];
                if !std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("before")) {
                    a.split_letters();
                    eprintln!("letters: {} ({} shapes)", a.status, a.doc.shapes.len());
                    if let Some(&id) = a.selection.get(1)
                        && let Some(s) = a.doc.find_mut(id)
                    {
                        let c = s.bbox().center();
                        s.rotate_about(20.0, c);
                        s.ty += 25.0;
                    }
                }
            }
            // RAYETCH_OPEN=textpath (for testing): a text applied to a circle, slid along it by 40 mm
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("textpath")) {
                use model::{Geometry, Shape};
                let c = a.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: 60.0, ry: 60.0 }, 0, 200.0, 200.0));
                a.new_text = "RayEtch sul cerchio".into();
                let t = a.make_text_shape([200.0, 200.0]);
                a.selection = vec![t, c];
                a.text_on_path();
                if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("slide"))
                    && let Some(s) = a.doc.find_mut(t)
                {
                    if let Geometry::Text { style, .. } = &mut s.geom {
                        style.path_offset = 40.0;
                    }
                    s.geom.rebuild_text();
                }
            }
            // RAYETCH_OPEN=nest (for testing): scattered shapes nested by their real outlines
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("nest")) {
                use model::{Geometry, Shape};
                let mut ids = Vec::new();
                // nest,many: 60 objects, to see how the search keeps up
                let count = if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("many")) { 60 } else { 14 };
                // nest,stars: the person's picture 47: a drawn 280 × 154 mm sheet and 12 stars of
                // several sizes beside it
                let stars = std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("stars"));
                if stars {
                    ids.push(a.doc.add_shape(Shape::new(0, Geometry::Rect { w: 280.0, h: 154.0, radius: 0.0 }, 0, 140.0, 323.0)));
                }
                for k in 0..if stars { 12 } else { count } {
                    let (x, y) = (30.0 + (k * 37 % 300) as f64, 60.0 + (k * 53 % 280) as f64);
                    let g = match k % 3 {
                        _ if stars => {
                            let r = [12.0, 20.0, 28.0, 36.0][k % 4];
                            Geometry::Star { points: 5, rx: r, ry: r, inner: 0.45, middle: None }
                        }
                        0 => Geometry::Star { points: 5, rx: 30.0, ry: 30.0, inner: 0.4, middle: None },
                        1 => Geometry::Ellipse { rx: 25.0, ry: 15.0 },
                        _ => Geometry::Rect { w: 70.0, h: 20.0, radius: 0.0 },
                    };
                    let (x, y) = if stars { (300.0 + (k % 3) as f64 * 35.0, 40.0 + (k / 3) as f64 * 45.0) } else { (x, y) };
                    ids.push(a.doc.add_shape(Shape::new(0, g, 0, x, y)));
                }
                // nest,target: a 200 × 150 mm rectangle selected too is the target they go into
                if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("target")) {
                    ids.push(a.doc.add_shape(Shape::new(0, Geometry::Rect { w: 200.0, h: 150.0, radius: 0.0 }, 1, 200.0, 150.0)));
                }
                a.selection = ids;
                eprintln!("sheet: {:?}", a.sheet_candidate());
                // nest,dialog: the window open; nest,quick: the quick nest; else the true nest for
                // 2 s (nest,long: 10 s), turns allowed, 2 mm padding
                let v = std::env::var("RAYETCH_OPEN").unwrap_or_default();
                if v.contains("dialog") {
                    a.open_nest_dialog();
                    if let Some(d) = a.nest_dialog.as_mut() {
                        d.o.quick = v.contains("quick");
                    }
                } else if v.contains("live") {
                    // nest,live: the true nest's window while it searches
                    let sheet = a.sheet_candidate().filter(|c| c.1).map(|c| c.0);
                    a.start_nest(nesting::NestOptions { quick: false, padding: 2.0, lock_rotation: false, seconds: 45, ..Default::default() }, sheet);
                } else {
                    let seconds = if v.contains("long") { 10 } else if v.contains("express") { 15 } else if v.contains("standard") { 90 } else { 2 };
                    let step = std::env::var("RAYETCH_NEST_STEP").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
                    let o = nesting::NestOptions { quick: v.contains("quick"), padding: 2.0, lock_rotation: false, seconds, step, ..Default::default() };
                    let t0 = std::time::Instant::now();
                    let tries = a.nest_blocking(o);
                    eprintln!("nest: {} ({} layouts in {:.2} s)", a.status, tries, t0.elapsed().as_secs_f64());
                }
                // nest,check: report any two nested shapes whose outlines overlap
                if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("check")) {
                    let n = a.doc.shapes.len();
                    // the 200 × 150 target holds them all: it isn't an overlap
                    let sheet = |s: &Shape| matches!(s.geom, Geometry::Rect { w, h, .. } if w == 200.0 && h == 150.0);
                    for i in 0..n {
                        for j in i + 1..n {
                            if sheet(&a.doc.shapes[i]) || sheet(&a.doc.shapes[j]) {
                                continue;
                            }
                            let r = combine::combine(&a.doc.shapes[i].world_paths(), &a.doc.shapes[j].world_paths(), combine::CombineOp::Intersect);
                            if !r.is_empty() {
                                eprintln!("overlap {i} {j}");
                            }
                        }
                    }
                }
            }
            // RAYETCH_OPEN=measure (for testing): ruler on the first shape's second piece
            if std::env::var("RAYETCH_OPEN").is_ok_and(|v| v.contains("measure")) {
                a.tool = app::Tool::Measure;
                a.measure.open = true;
                a.measure.shape = a.doc.shapes.first().map(|s| s.id);
                a.measure.prim = Some(1);
            }
            a
        }
    }
}

/// The window and Dock/taskbar icon, built into the program (assets/icon.png, made by
/// `cargo run --example make_icon`).
/// How the window is drawn. Windows: wgpu on DirectX 12 (see wgpu_options), because OpenGL
/// drew a garbled, frozen window on the person's 2011 PC; if wgpu can't start at all, OpenGL.
/// macOS and Linux: OpenGL (glow), which runs smoothly on the same PC under Linux Mint.
/// RAYETCH_RENDERER=wgpu or =opengl, or "wgpu"/"opengl" in renderer.json beside the
/// settings, picks one by hand.
fn renderer() -> eframe::Renderer {
    let choice = std::env::var("RAYETCH_RENDERER").ok().or_else(|| crate::i18n::load_json::<String>("renderer.json"));
    match choice.map(|v| v.to_ascii_lowercase()).as_deref() {
        Some("wgpu" | "directx" | "dx12") => eframe::Renderer::Wgpu,
        Some("opengl" | "gl" | "glow") => eframe::Renderer::Glow,
        _ if cfg!(windows) => eframe::Renderer::Wgpu,
        _ => eframe::Renderer::Glow,
    }
}

fn app_icon() -> eframe::egui::IconData {
    let png = include_bytes!("../assets/icon.png");
    match image::load_from_memory(png) {
        Ok(img) => {
            let img = img.resize_exact(256, 256, image::imageops::FilterType::Triangle).to_rgba8();
            let (width, height) = img.dimensions();
            eframe::egui::IconData { rgba: img.into_raw(), width, height }
        }
        Err(_) => eframe::egui::IconData::default(),
    }
}
