//! KnobMan-RS GUI — native Rust replacement for JKnobMan.
//! Preview rendering runs on a background thread pool; the UI never blocks.

// no console window behind the GUI on Windows
#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui;
use rayon::prelude::*;
use knobman_core::params::{Kind, ParamDef, EFF_ANIM_TABLE, EFF_DEFS, EFF_GROUPS, PRIM_DEFS, PRIM_TYPES};
use knobman_core::{profile, render, Bitmap, Col, Project};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod config;
use config::{Config, Lang};

struct RenderReq {
    gen: u64,
    proj: Project,
    frames: i32,
}

struct RenderRes {
    gen: u64,
    strip: Arc<Bitmap>,
    /// oversampled strip before decimation, for the "oversampled" view mode
    raw: Arc<Bitmap>,
    millis: f64,
    previews: Vec<(Arc<Bitmap>, Arc<Bitmap>)>,
}

/// Progress messages from a background export job.
enum ExportMsg {
    Progress(usize, usize),
    Stage(String),
    Done(Result<(), String>),
}

struct ExportJob {
    rx: Receiver<ExportMsg>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    path: String,
    mode: String,
    done: usize,
    total: usize,
    stage: String,
}

fn spawn_worker() -> (Sender<RenderReq>, Receiver<RenderRes>) {
    let (tx_req, rx_req) = channel::<RenderReq>();
    let (tx_res, rx_res) = channel::<RenderRes>();
    std::thread::spawn(move || {
        while let Ok(mut req) = rx_req.recv() {
            // coalesce: keep only the newest pending request
            while let Ok(newer) = rx_req.try_recv() {
                req = newer;
            }
            let t0 = Instant::now();
            let w = req.proj.prefs.width();
            let h = req.proj.prefs.height();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let raw = render::render_strip(&req.proj, req.frames, w, h, req.proj.prefs.alignhorz != 0);
                let strip = render::decimate_strip(&raw, req.proj.prefs.oversampling);
                (raw, strip)
            }));
            let (raw, strip) = match result {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("render worker panic: {e:?}");
                    continue;
                }
            };
            // per-layer first/last frame previews at output size
            let ow = req.proj.prefs.out_w.max(1) as usize;
            let oh = req.proj.prefs.out_h.max(1) as usize;
            let previews: Vec<(Arc<Bitmap>, Arc<Bitmap>)> = (0..req.proj.layers.len())
                .map(|i| {
                    let mut a = Bitmap::new(ow, oh);
                    let mut b = Bitmap::new(ow, oh);
                    render::render_layer_frame(&req.proj, i, &mut a, false, 0, 0, ow, oh, 0, 1);
                    render::render_layer_frame(&req.proj, i, &mut b, false, 0, 0, ow, oh, 1, 1);
                    (Arc::new(a), Arc::new(b))
                })
                .collect();
            let _ = tx_res.send(RenderRes {
                gen: req.gen,
                strip: Arc::new(strip),
                raw: Arc::new(raw),
                millis: t0.elapsed().as_secs_f64() * 1000.0,
                previews,
            });
        }
    });
    (tx_req, rx_res)
}

struct App {
    proj: Project,
    file: Option<String>,
    cur_layer: usize,
    gen: u64,
    dirty: bool,
    tx: Sender<RenderReq>,
    rx: Receiver<RenderRes>,
    strip: Option<Arc<Bitmap>>,
    strip_tex: Option<egui::TextureHandle>,
    frame_tex: Option<egui::TextureHandle>,
    strip_gen: u64,
    frame: i32,
    playing: bool,
    last_advance: Instant,
    zoom: f32,
    undo: Vec<Project>,
    redo: Vec<Project>,
    status: String,
    render_ms: f64,
    show_strip: bool,
    os_view: bool,
    raw_strip: Option<Arc<Bitmap>>,
    export_job: Option<ExportJob>,
    exit_after_export: bool,
    shot: Option<String>,
    shot_pending: bool,
    last_frame: i32,
    curve_sel: usize,
    curve_drag: Option<usize>,
    shape_drag: Option<(usize, usize)>, // (part, vertex*3+kind) kind 0=in 1=point 2=out
    pipette: bool,
    pending_gen: Option<u64>,
    cfg: Config,
    lang: Lang,
    shortcuts: std::collections::HashMap<String, config::Shortcut>,
    previews: Vec<(Arc<Bitmap>, Arc<Bitmap>)>,
    thumbs: Vec<(egui::TextureHandle, egui::TextureHandle)>,
    thumbs_gen: u64,
    magnifier: bool,
    test_icon: bool,
    open_groups: std::collections::HashSet<String>,
    layer_list_h: f32,
    frame_count: u32,
    renaming: Option<usize>,
    rename_buf: String,
    rename_focus: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_cjk(&cc.egui_ctx);
        cc.egui_ctx.style_mut(|s| {
            s.spacing.scroll.floating = false;
        });
        let (tx, rx) = spawn_worker();
        let cfg = config::load_config();
        let lang = Lang::load(&cfg.lang);
        let shortcuts = config::load_shortcuts(&cfg.shortcuts);
        let zoom = cfg.zoom;
        let show_strip = cfg.show_strip;
        let mut app = App {
            proj: Project::default(),
            file: None,
            cur_layer: 0,
            gen: 0,
            dirty: true,
            tx,
            rx,
            strip: None,
            strip_tex: None,
            frame_tex: None,
            strip_gen: 0,
            frame: 0,
            playing: false,
            last_advance: Instant::now(),
            zoom,
            undo: Vec::new(),
            redo: Vec::new(),
            status: "New project".into(),
            render_ms: 0.0,
            show_strip,
            os_view: false,
            raw_strip: None,
            export_job: None,
            exit_after_export: false,
            shot: std::env::args().position(|a| a == "--shot").and_then(|i| std::env::args().nth(i + 1)),
            shot_pending: false,
            last_frame: 0,
            curve_sel: 0,
            curve_drag: None,
            shape_drag: None,
            pipette: false,
            pending_gen: None,
            cfg,
            lang,
            shortcuts,
            previews: Vec::new(),
            thumbs: Vec::new(),
            thumbs_gen: u64::MAX,
            magnifier: false,
            test_icon: false,
            open_groups: std::env::args()
                .skip_while(|a| a != "--open")
                .skip(1)
                .take_while(|a| !a.starts_with("--"))
                .collect(),
            layer_list_h: 170.0,
            frame_count: 0,
            renaming: None,
            rename_buf: String::new(),
            rename_focus: false,
        };
        // open file given on command line
        if let Some(path) = std::env::args().nth(1) {
            if !path.starts_with("--") {
                app.open(path);
            }
        }
        if std::env::args().any(|a| a == "--test") {
            app.test_icon = true;
        }
        if std::env::args().any(|a| a == "--osview") {
            app.os_view = true;
        }
        if let Some(i) = std::env::args().position(|a| a == "--export") {
            let mode = std::env::args().nth(i + 1).unwrap_or_else(|| "png".to_string());
            if let Some(p) = std::env::args().nth(i + 2) {
                app.start_export(&mode, p);
                // headless self-test: quit once the job finishes
                app.exit_after_export = !std::env::args().any(|a| a == "--shot");
            }
        }
        if let Some(i) = std::env::args().position(|a| a == "--layer") {
            if let Some(n) = std::env::args().nth(i + 1).and_then(|s| s.parse::<usize>().ok()) {
                app.cur_layer = n.min(app.proj.layers.len().saturating_sub(1));
            }
        }
        let _ = cc;
        app
    }

    fn push_recent(&mut self, path: &str) {
        self.cfg.recent.retain(|p| p != path);
        self.cfg.recent.insert(0, path.to_string());
        self.cfg.recent.truncate(8);
        config::save_config(&self.cfg);
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn push_undo(&mut self) {
        self.undo.push(self.proj.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn undo(&mut self) {
        if let Some(p) = self.undo.pop() {
            self.redo.push(self.proj.clone());
            self.proj = p;
            self.cur_layer = self.cur_layer.min(self.proj.layers.len().saturating_sub(1));
            self.touch();
        }
    }
    fn redo(&mut self) {
        if let Some(p) = self.redo.pop() {
            self.undo.push(self.proj.clone());
            self.proj = p;
            self.touch();
        }
    }

    fn open(&mut self, path: String) {
        match profile::load_project(&path) {
            Ok(p) => {
                self.proj = p;
                self.file = Some(path.clone());
                self.cur_layer = 0;
                self.frame = 0;
                self.undo.clear();
                self.redo.clear();
                self.status = format!("Loaded {path}");
                self.push_recent(&path);
                self.touch();
            }
            Err(e) => self.status = format!("Load failed: {e}"),
        }
    }

    fn thumbnail(&self) -> Bitmap {
        let w = self.proj.prefs.width();
        let h = self.proj.prefs.height();
        let f0 = render::render_frame(&self.proj, 0, self.proj.prefs.preview_frames - 1, w, h);
        render::decimate_strip(&f0, self.proj.prefs.oversampling)
    }

    fn save(&mut self, path: Option<String>) {
        let path = path.or_else(|| self.file.clone());
        let Some(path) = path else {
            if let Some(p) = rfd::FileDialog::new().add_filter("Knob", &["knob"]).save_file() {
                self.save(Some(p.to_string_lossy().into_owned()));
            }
            return;
        };
        let thumb = self.thumbnail();
        match profile::save_project(&self.proj, &path, &thumb) {
            Ok(()) => {
                self.file = Some(path.clone());
                self.status = format!("Saved {path}");
                self.push_recent(&path);
            }
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }

    fn export(&mut self, mode: &str) {
        if self.export_job.is_some() {
            self.status = "Export already running".to_string();
            return;
        }
        let (filter, ext): (&[&str], &str) = match mode {
            "apng" => (&["png", "apng"], "png"),
            "gif" => (&["gif"], "gif"),
            "tga" => (&["tga"], "tga"),
            "frames" => (&["png"], "png"),
            _ => (&["png"], "png"),
        };
        let Some(path) = rfd::FileDialog::new().add_filter(filter[0].to_uppercase(), filter).save_file()
        else {
            return;
        };
        let mut path = path.to_string_lossy().into_owned();
        if !path.ends_with(&format!(".{ext}")) && mode != "frames" {
            path = format!("{path}.{ext}");
        }
        self.start_export(mode, path);
    }

    /// Spawn the background export job (also used by the --export self-test).
    fn start_export(&mut self, mode: &str, path: String) {
        if self.export_job.is_some() {
            self.status = "Export already running".to_string();
            return;
        }
        // background job with per-frame progress, like the original's
        // progress dialog; the UI thread never blocks on rendering/encoding
        let proj = self.proj.clone();
        let frames = proj.prefs.render_frames.max(1) as usize;
        let mode = mode.to_string();
        let (tx, rx) = channel::<ExportMsg>();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel2 = cancel.clone();
        let path2 = path.clone();
        let mode2 = mode.clone();
        std::thread::spawn(move || {
            use std::sync::atomic::Ordering::Relaxed;
            let w = proj.prefs.width();
            let h = proj.prefs.height();
            let horz = proj.prefs.alignhorz != 0;
            // chunked parallel rendering (rayon) with per-frame progress,
            // so exports stay as fast as the preview worker
            let tx = Arc::new(std::sync::Mutex::new(tx));
            let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let chunk = 8usize;
            let nchunks = (frames + chunk - 1) / chunk;
            let cells: Vec<(usize, Bitmap)> = (0..nchunks)
                .into_par_iter()
                .map(|c| {
                    let lo = c * chunk;
                    let hi = ((c + 1) * chunk).min(frames);
                    let (cw, ch) = if horz { (w * (hi - lo), h) } else { (w, h * (hi - lo)) };
                    let mut part = Bitmap::new(cw, ch);
                    for f in lo..hi {
                        if cancel2.load(Relaxed) {
                            break;
                        }
                        let bmp = render::render_frame(&proj, f as i32, frames as i32 - 1, w, h);
                        let (dx, dy) = if horz { (w * (f - lo), 0) } else { (0, h * (f - lo)) };
                        for y in 0..h {
                            for x in 0..w {
                                part.set_pix(dx + x, dy + y, bmp.get_pix(x, y));
                            }
                        }
                        let n = done.fetch_add(1, Relaxed) + 1;
                        let _ = tx.lock().unwrap().send(ExportMsg::Progress(n, frames));
                    }
                    (lo, part)
                })
                .collect();
            if cancel2.load(Relaxed) {
                let _ = tx.lock().unwrap().send(ExportMsg::Done(Err("Export cancelled".to_string())));
                return;
            }
            let (sw, sh) = if horz { (w * frames, h) } else { (w, h * frames) };
            let mut raw = Bitmap::new(sw, sh);
            for (lo, part) in cells {
                let (dx, dy) = if horz { (w * lo, 0) } else { (0, h * lo) };
                for y in 0..part.h {
                    for x in 0..part.w {
                        raw.set_pix(dx + x, dy + y, part.get_pix(x, y));
                    }
                }
            }
            let _ = tx.lock().unwrap().send(ExportMsg::Stage("downscaling".to_string()));
            let strip = render::decimate_strip(&raw, proj.prefs.oversampling);
            let _ = tx.lock().unwrap().send(ExportMsg::Stage(format!("writing {mode}")));
            let p = &proj.prefs;
            let res = match mode.as_str() {
                "apng" => knobman_core::anim::write_apng(&path2, &strip, frames, horz, p.loop_, p.duration, p.bidir != 0),
                "gif" => knobman_core::anim::write_gif(&path2, &strip, frames, horz, p.loop_, p.duration, p.bidir != 0),
                "frames" => knobman_core::anim::write_frames(&path2, &strip, frames, horz, "png"),
                "tga" => knobman_core::export::write_tga(&strip, &path2, 0, 0, strip.w, strip.h),
                // exports keep alpha: BkColor is a preview-only backdrop,
                // matching the original (background fill only for non-alpha formats)
                _ => strip.write_png(&path2),
            };
            let _ = tx.lock().unwrap().send(ExportMsg::Done(res.map_err(|e| e.to_string())));
        });
        self.export_job = Some(ExportJob {
            rx,
            cancel,
            path,
            mode: mode2,
            done: 0,
            total: frames,
            stage: "rendering".to_string(),
        });
    }

    fn request_render(&mut self) {
        self.gen += 1;
        let _ = self.tx.send(RenderReq {
            gen: self.gen,
            proj: self.proj.clone(),
            frames: self.proj.prefs.preview_frames.max(1),
        });
        self.pending_gen = Some(self.gen);
        self.dirty = false;
    }

    fn poll_render(&mut self, ctx: &egui::Context) {
        while let Ok(res) = self.rx.try_recv() {
            if res.gen >= self.strip_gen {
                self.strip_gen = res.gen;
                if self.pending_gen.map(|g| res.gen >= g).unwrap_or(false) {
                    self.pending_gen = None;
                }
                self.strip = Some(res.strip);
                self.raw_strip = Some(res.raw);
                self.previews = res.previews;
                self.thumbs = self
                    .previews
                    .iter()
                    .enumerate()
                    .map(|(i, (a, b))| {
                        (
                            Self::texture(ctx, &format!("th{}_{}a", res.gen, i), a),
                            Self::texture(ctx, &format!("th{}_{}b", res.gen, i), b),
                        )
                    })
                    .collect();
                self.thumbs_gen = res.gen;
                self.strip_tex = None;
                self.frame_tex = None;
                self.render_ms = res.millis;
                ctx.request_repaint();
            }
        }
    }

    /// Strip shown in the center panel: oversampled raw render in os_view
    /// mode, decimated target-size strip otherwise.
    fn disp_strip(&self) -> Option<&Arc<Bitmap>> {
        if self.os_view {
            self.raw_strip.as_ref()
        } else {
            self.strip.as_ref()
        }
    }

    fn frame_bitmap(&self) -> Option<Bitmap> {
        let strip = self.disp_strip()?;
        let n = self.proj.prefs.preview_frames.max(1) as usize;
        let horz = self.proj.prefs.alignhorz != 0;
        let fw = if horz { strip.w / n } else { strip.w };
        let fh = if horz { strip.h } else { strip.h / n };
        let f = (self.frame as usize).min(n - 1);
        let (dx, dy) = if horz { (fw * f, 0) } else { (0, fh * f) };
        let mut out = Bitmap::new(fw, fh);
        for y in 0..fh {
            for x in 0..fw {
                out.set_pix(x, y, strip.get_pix(dx + x, dy + y));
            }
        }
        Some(out)
    }

    fn texture(ctx: &egui::Context, name: &str, bmp: &Bitmap) -> egui::TextureHandle {
        let img = egui::ColorImage::from_rgba_unmultiplied([bmp.w, bmp.h], &bmp.to_rgba8());
        ctx.load_texture(name, img, egui::TextureOptions::NEAREST)
    }
}

/// Preview backdrop: BkColor shows through transparent pixels (display only,
/// like the original PreviewPanel.SetBg; exports keep alpha).
fn paint_preview_bg(ui: &egui::Ui, size: egui::Vec2, bk: Col) {
    ui.painter().rect_filled(
        egui::Rect::from_min_size(ui.cursor().min, size),
        0.0,
        egui::Color32::from_rgb(bk.r as u8, bk.g as u8, bk.b as u8),
    );
}

/// Eyedropper toggle button with a drawn pipette icon.
fn pipette_button(ui: &mut egui::Ui, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::click());
    let style = ui.style();
    let visuals = style.interact(&resp);
    if active || resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, visuals.bg_fill);
    }
    let fg = if active { visuals.fg_stroke.color } else { ui.visuals().text_color() };
    let p = |fx: f32, fy: f32| rect.min + egui::vec2(fx * rect.width(), fy * rect.height());
    let painter = ui.painter();
    painter.circle_filled(p(0.76, 0.24), rect.height() * 0.14, fg); // bulb
    painter.line_segment([p(0.66, 0.34), p(0.36, 0.64)], egui::Stroke::new(2.6, fg)); // tube
    painter.line_segment([p(0.36, 0.64), p(0.22, 0.78)], egui::Stroke::new(1.4, fg)); // tip
    resp.on_hover_text("Pipette: click the preview to pick a color into the current layer")
}

/// Render a list of effect defs (triplets as single rows, others normally).
fn render_eff_defs(
    ui: &mut egui::Ui,
    app: &mut App,
    idx: usize,
    defs: &[&ParamDef],
    trips: &[(&str, &str, &str)],
    consumed: &std::collections::HashSet<&str>,
    changed: &mut bool,
) {
    for d in defs {
        let mut map = app.proj.layers[idx].eff.clone();
        let proj_clone = app.proj.clone();
        let hit = if let Some((a, f, t)) = trips.iter().find(|(_, f, _)| *f == d.key) {
            anim_row_ui(ui, &mut map, f, t, a, &mut app.undo, &proj_clone)
        } else if consumed.contains(d.key) {
            continue;
        } else {
            param_ui(ui, &mut map, d, &mut app.undo, &proj_clone)
        };
        if hit {
            *changed = true;
        }
        app.proj.layers[idx].eff = map;
    }
}

/// One-line animated parameter row: [from] [curve] [to], "to" disabled when off.
/// Mirrors the original JKnobMan EffPanel layout.
fn anim_row_ui(
    ui: &mut egui::Ui,
    map: &mut knobman_core::params::ParamMap,
    from_key: &str,
    to_key: &str,
    anim_key: &str,
    undo: &mut Vec<Project>,
    proj: &Project,
) -> bool {
    let Some(fd) = knobman_core::params::def(from_key) else { return false };
    let Some(td) = knobman_core::params::def(to_key) else { return false };
    let Some(ad) = knobman_core::params::def(anim_key) else { return false };
    let label = fd.label.trim_end_matches(" from");
    let mut from = map.f(from_key);
    let mut to = map.f(to_key);
    let mut anim = map.i(anim_key);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([72.0, 18.0], egui::Label::new(label).truncate());
        let r = ui.add_sized(
            [58.0, 18.0],
            egui::DragValue::new(&mut from).range(fd.min..=fd.max).speed(0.5).max_decimals(2),
        );
        if r.drag_started() || r.clicked() {
            undo.push(proj.clone());
        }
        if r.changed() {
            map.set_f(from_key, from);
            changed = true;
        }
        let short = match anim {
            0 => "off".to_string(),
            1 => "lin".to_string(),
            n => format!("C{}", n - 1),
        };
        let old = anim;
        egui::ComboBox::from_id_salt(anim_key)
            .selected_text(short)
            .width(44.0)
            .show_ui(ui, |ui| {
                for (i, o) in ad.opts.iter().enumerate() {
                    ui.selectable_value(&mut anim, i as i32, *o);
                }
            });
        if anim != old {
            undo.push(proj.clone());
            map.set_i(anim_key, anim);
            changed = true;
        }
        let r = ui
            .add_enabled_ui(anim != 0, |ui| {
                ui.add_sized(
                    [58.0, 18.0],
                    egui::DragValue::new(&mut to).range(td.min..=td.max).speed(0.5).max_decimals(2),
                )
            })
            .inner;
        if r.drag_started() || r.clicked() {
            undo.push(proj.clone());
        }
        if r.changed() {
            map.set_f(to_key, to);
            changed = true;
        }
    });
    changed
}

/// Bezier shape editor: drag points/handles, double-click add, right-click remove.
fn shape_ui(ui: &mut egui::Ui, app: &mut App) -> bool {
    let mut changed = false;
    let idx = app.cur_layer;
    let fill = app.proj.layers[idx].prim.i("PrimFill") != 0;
    let mut parts = knobman_core::shape::parse_shape(&app.proj.layers[idx].prim.s("PrimShape"));
    ui.horizontal(|ui| {
        if ui.button("SVG import…").clicked() {
            if let Some(p) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).pick_file() {
                if let Ok(txt) = std::fs::read_to_string(p) {
                    if let Some(s) = txt.find("d=\"") {
                        let rest = &txt[s + 3..];
                        if let Some(e) = rest.find('"') {
                            app.push_undo();
                            parts = knobman_core::shape::svg_import(&rest[..e]);
                            changed = true;
                        }
                    }
                }
            }
        }
        if ui.button("SVG export…").clicked() {
            if let Some(p) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).save_file() {
                let svg = knobman_core::shape::svg_export(&parts, fill);
                let _ = std::fs::write(p, svg);
            }
        }
        if ui.button("clear").clicked() {
            app.push_undo();
            parts.clear();
            changed = true;
        }
    });
    // Square editing zone scaling with the panel width. Shape space is
    // 0..512 with (256,256) at the center, like the original 512x512 Graph.
    let side = ui.available_width();
    let size = egui::vec2(side, side);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 2.0, egui::Color32::from_gray(24));
    painter.rect_stroke(rect, 2.0, egui::Stroke::new(1.0, egui::Color32::from_gray(60)), egui::StrokeKind::Inside);
    let to_screen = |x: f64, y: f64| -> egui::Pos2 {
        egui::pos2(rect.left() + (x / 512.0) as f32 * rect.width(), rect.top() + (y / 512.0) as f32 * rect.height())
    };
    let from_screen = |p: egui::Pos2| -> (f64, f64) {
        (
            ((p.x - rect.left()) / rect.width() * 512.0).clamp(0.0, 512.0) as f64,
            ((p.y - rect.top()) / rect.height() * 512.0).clamp(0.0, 512.0) as f64,
        )
    };
    // guides like the original Graph: output square, inscribed circle,
    // and a center cross (one vertical + one horizontal line)
    let guide = egui::Stroke::new(1.0, egui::Color32::from_gray(55));
    painter.rect_stroke(
        egui::Rect::from_min_max(to_screen(128.0, 128.0), to_screen(384.0, 384.0)),
        0.0,
        guide,
        egui::StrokeKind::Inside,
    );
    painter.circle_stroke(to_screen(256.0, 256.0), rect.width() * 0.25, guide);
    let cross = egui::Stroke::new(1.0, egui::Color32::from_gray(85));
    painter.line(vec![to_screen(256.0, 0.0), to_screen(256.0, 512.0)], cross);
    painter.line(vec![to_screen(0.0, 256.0), to_screen(512.0, 256.0)], cross);
    for part in &parts {
        let poly: Vec<egui::Pos2> = knobman_core::shape::outline(part, fill, 12)
            .iter()
            .map(|&(x, y)| to_screen(x, y))
            .collect();
        if fill && poly.len() >= 3 {
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: poly.clone(),
                closed: true,
                fill: egui::Color32::from_rgba_unmultiplied(255, 192, 192, 70),
                stroke: egui::epaint::PathStroke::NONE,
            }));
        }
        if poly.len() >= 2 {
            painter.add(egui::Shape::line(poly, egui::Stroke::new(1.5, egui::Color32::from_rgb(90, 160, 255))));
        }
        for v in part {
            let p = to_screen(v[2], v[3]);
            let hi = to_screen(v[0], v[1]);
            let ho = to_screen(v[4], v[5]);
            painter.line(vec![p, hi], egui::Stroke::new(1.0, egui::Color32::from_gray(90)));
            painter.line(vec![p, ho], egui::Stroke::new(1.0, egui::Color32::from_gray(90)));
            painter.circle_filled(hi, 2.5, egui::Color32::from_gray(150));
            painter.circle_filled(ho, 2.5, egui::Color32::from_gray(150));
            painter.circle_filled(p, 4.0, egui::Color32::WHITE);
        }
    }
    let nearest = |parts: &knobman_core::shape::Parts, p: egui::Pos2| -> Option<(usize, usize)> {
        let mut best = None;
        let mut bd = 8.0f32;
        for (pi, part) in parts.iter().enumerate() {
            for (vi, v) in part.iter().enumerate() {
                for kind in [1usize, 0, 2] {
                    let (x, y) = match kind {
                        0 => (v[0], v[1]),
                        1 => (v[2], v[3]),
                        _ => (v[4], v[5]),
                    };
                    let d = to_screen(x, y).distance(p);
                    if d < bd {
                        bd = d;
                        best = Some((pi, vi * 3 + kind));
                    }
                }
            }
        }
        best
    };
    if resp.drag_started() {
        if let Some(p) = resp.interact_pointer_pos() {
            app.shape_drag = nearest(&parts, p);
            if app.shape_drag.is_some() {
                app.push_undo();
            }
        }
    }
    if resp.dragged() {
        if let (Some((pi, slot)), Some(p)) = (app.shape_drag, resp.interact_pointer_pos()) {
            let (x, y) = from_screen(p);
            let vi = slot / 3;
            let kind = slot % 3;
            if let Some(v) = parts.get_mut(pi).and_then(|part| part.get_mut(vi)) {
                if kind == 1 {
                    let d = resp.drag_delta();
                    let dx = (d.x / rect.width() * 512.0) as f64;
                    let dy = (d.y / rect.height() * 512.0) as f64;
                    for k in 0..6 {
                        v[k] = (v[k] + if k % 2 == 0 { dx } else { dy }).clamp(0.0, 512.0);
                    }
                } else {
                    let (a, b) = if kind == 0 { (0, 1) } else { (4, 5) };
                    v[a] = x;
                    v[b] = y;
                }
                changed = true;
            }
        }
    }
    if resp.drag_stopped() {
        app.shape_drag = None;
    }
    if resp.double_clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let (x, y) = from_screen(p);
            app.push_undo();
            let v = [x, y, x, y, x, y];
            if parts.is_empty() {
                parts.push(vec![v]);
            } else {
                // append to nearest part by centroid
                let mut bi = 0;
                let mut bd = f32::MAX;
                for (pi, part) in parts.iter().enumerate() {
                    let cx: f64 = part.iter().map(|v| v[2]).sum::<f64>() / part.len() as f64;
                    let cy: f64 = part.iter().map(|v| v[3]).sum::<f64>() / part.len() as f64;
                    let d = to_screen(cx, cy).distance(p);
                    if d < bd {
                        bd = d;
                        bi = pi;
                    }
                }
                parts[bi].push(v);
            }
            changed = true;
        }
    }
    if resp.secondary_clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            if let Some((pi, slot)) = nearest(&parts, p) {
                if slot % 3 == 1 {
                    app.push_undo();
                    parts[pi].remove(slot / 3);
                    if parts[pi].is_empty() {
                        parts.remove(pi);
                    }
                    changed = true;
                }
            }
        }
    }
    ui.label("drag points/handles · double-click add · right-click remove");
    if changed {
        app.proj.layers[idx].prim.set_s("PrimShape", &knobman_core::shape::format_shape(&parts));
    }
    changed
}

/// Animation curve editor: drag points, double-click to add, right-click to remove.
fn curve_ui(ui: &mut egui::Ui, app: &mut App) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Curve");
        let mut sel = app.curve_sel;
        egui::ComboBox::from_id_salt("curvesel")
            .selected_text(format!("{}", sel + 1))
            .show_ui(ui, |ui| {
                for i in 0..8 {
                    ui.selectable_value(&mut sel, i, format!("Curve {}", i + 1));
                }
            });
        app.curve_sel = sel;
        let mut sr = app.proj.curves[sel].stepreso;
        if ui.add(egui::DragValue::new(&mut sr).range(0..=100).prefix("steps ")).changed() {
            app.push_undo();
            app.proj.curves[sel].stepreso = sr;
            changed = true;
        }
    });
    let sel = app.curve_sel;
    let size = egui::vec2(ui.available_width().min(220.0), 150.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 2.0, egui::Color32::from_gray(24));
    painter.rect_stroke(rect, 2.0, egui::Stroke::new(1.0, egui::Color32::from_gray(60)), egui::StrokeKind::Inside);
    let to_screen = |tm: f32, lv: f32| -> egui::Pos2 {
        egui::pos2(rect.left() + tm / 100.0 * rect.width(), rect.bottom() - lv / 100.0 * rect.height())
    };
    let from_screen = |p: egui::Pos2| -> (f32, f32) {
        (
            ((p.x - rect.left()) / rect.width() * 100.0).clamp(0.0, 100.0),
            ((rect.bottom() - p.y) / rect.height() * 100.0).clamp(0.0, 100.0),
        )
    };
    // grid
    for g in [25.0, 50.0, 75.0] {
        let a = to_screen(g, 0.0);
        let b = to_screen(g, 100.0);
        painter.line(vec![a, b], egui::Stroke::new(1.0, egui::Color32::from_gray(40)));
        let a = to_screen(0.0, g);
        let b = to_screen(100.0, g);
        painter.line(vec![a, b], egui::Stroke::new(1.0, egui::Color32::from_gray(40)));
    }
    let curve = app.proj.curves[sel].clone();
    let mut pts: Vec<usize> = (0..12).filter(|&i| curve.tm[i] >= 0).collect();
    pts.sort_by_key(|&i| curve.tm[i]);
    let poly: Vec<egui::Pos2> = pts.iter().map(|&i| to_screen(curve.tm[i] as f32, curve.lv[i] as f32)).collect();
    if poly.len() >= 2 {
        painter.add(egui::Shape::line(poly.clone(), egui::Stroke::new(1.5, egui::Color32::from_rgb(90, 160, 255))));
    }
    for (n, &i) in pts.iter().enumerate() {
        let p = to_screen(curve.tm[i] as f32, curve.lv[i] as f32);
        let endpoint = n == 0 || n == pts.len() - 1;
        painter.circle_filled(p, 4.0, if endpoint { egui::Color32::from_rgb(255, 200, 80) } else { egui::Color32::WHITE });
    }
    let nearest = |p: egui::Pos2| -> Option<usize> {
        let mut best = None;
        let mut bd = 10.0f32;
        for &i in pts.iter() {
            let d = to_screen(curve.tm[i] as f32, curve.lv[i] as f32).distance(p);
            if d < bd {
                bd = d;
                best = Some(i);
            }
        }
        best
    };
    if resp.drag_started() {
        if let Some(p) = resp.interact_pointer_pos() {
            app.curve_drag = nearest(p);
            if app.curve_drag.is_some() {
                app.push_undo();
            }
        }
    }
    if resp.dragged() {
        if let (Some(i), Some(p)) = (app.curve_drag, resp.interact_pointer_pos()) {
            let (tm, lv) = from_screen(p);
            let c = &mut app.proj.curves[sel];
            if i != 0 && i != 11 {
                c.tm[i] = tm.round() as i32;
            }
            c.lv[i] = lv.round() as i32;
            changed = true;
        }
    }
    if resp.drag_stopped() {
        app.curve_drag = None;
    }
    if resp.double_clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let (tm, lv) = from_screen(p);
            app.push_undo();
            let c = &mut app.proj.curves[sel];
            if let Some(slot) = (1..11).find(|&i| c.tm[i] < 0) {
                c.tm[slot] = tm.round() as i32;
                c.lv[slot] = lv.round() as i32;
                changed = true;
            }
        }
    }
    if resp.secondary_clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            if let Some(i) = nearest(p) {
                if i != 0 && i != 11 {
                    app.push_undo();
                    let c = &mut app.proj.curves[sel];
                    c.tm[i] = -1;
                    c.lv[i] = -1;
                    changed = true;
                }
            }
        }
    }
    ui.label("drag points · double-click add · right-click remove");
    changed
}

/// Draw one parameter row; returns true if value changed.
fn param_ui(ui: &mut egui::Ui, map: &mut knobman_core::params::ParamMap, d: &ParamDef, app_undo: &mut Vec<Project>, proj: &Project) -> bool {
    let mut changed = false;
    let label = d.label;
    match d.kind {
        Kind::Check => {
            let mut v = map.i(d.key) != 0;
            let r = ui.checkbox(&mut v, label);
            if r.changed() {
                app_undo.push(proj.clone());
                map.set_i(d.key, v as i32);
                changed = true;
            }
        }
        Kind::Int => {
            let mut v = map.i(d.key);
            let r = ui.add(egui::DragValue::new(&mut v).range(d.min as i32..=d.max as i32).prefix(format!("{label}: ")));
            if r.drag_started() || r.clicked() {
                app_undo.push(proj.clone());
            }
            if r.changed() {
                map.set_i(d.key, v);
                changed = true;
            }
        }
        Kind::Val => {
            let mut v = map.f(d.key);
            let r = ui.add(
                egui::DragValue::new(&mut v)
                    .range(d.min..=d.max)
                    .speed(0.5)
                    .max_decimals(2)
                    .prefix(format!("{label}: ")),
            );
            if r.drag_started() || r.clicked() {
                app_undo.push(proj.clone());
            }
            if r.changed() {
                map.set_f(d.key, v);
                changed = true;
            }
        }
        Kind::Sel | Kind::Anim => {
            let mut v = map.i(d.key) as usize;
            let old = v;
            let opts = d.opts;
            if !opts.is_empty() {
                let cur = opts.get(v).copied().unwrap_or("?");
                egui::ComboBox::from_id_salt(d.key).selected_text(cur).show_ui(ui, |ui| {
                    for (i, o) in opts.iter().enumerate() {
                        ui.selectable_value(&mut v, i, *o);
                    }
                });
                if v != old {
                    app_undo.push(proj.clone());
                    map.set_i(d.key, v as i32);
                    changed = true;
                }
            }
        }
        Kind::Color => {
            let mut c = map.col(d.key);
            let mut rgb = [c.r as u8, c.g as u8, c.b as u8];
            ui.horizontal(|ui| {
                ui.label(label);
                let r = ui.color_edit_button_srgb(&mut rgb);
                if r.changed() {
                    app_undo.push(proj.clone());
                    map.set(d.key, knobman_core::params::ParamValue::C(Col::rgb(rgb[0] as i32, rgb[1] as i32, rgb[2] as i32)));
                    changed = true;
                }
            });
        }
        Kind::Text => {
            let mut s = map.s(d.key);
            ui.horizontal(|ui| {
                ui.label(label);
                let r = ui.add(egui::TextEdit::singleline(&mut s).desired_width(140.0));
                if r.changed() {
                    map.set_s(d.key, &s);
                    changed = true;
                }
            });
        }
        Kind::File => {
            let mut s = map.s(d.key);
            ui.horizontal(|ui| {
                ui.label(label);
                let r = ui.add(egui::TextEdit::singleline(&mut s).desired_width(110.0));
                if r.changed() {
                    map.set_s(d.key, &s);
                    changed = true;
                }
                if ui.button("…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_file() {
                        app_undo.push(proj.clone());
                        map.set_s(d.key, &p.to_string_lossy());
                        changed = true;
                    }
                }
            });
        }
    }
    changed
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_count += 1;
        self.poll_render(ctx);
        // export job progress
        let mut export_done = None;
        if let Some(job) = &mut self.export_job {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    ExportMsg::Progress(d, t) => {
                        job.done = d;
                        job.total = t;
                    }
                    ExportMsg::Stage(s) => job.stage = s,
                    ExportMsg::Done(r) => {
                        export_done = Some((r, job.path.clone(), job.total, job.mode.clone()));
                        break;
                    }
                }
            }
            if export_done.is_none() {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        }
        if let Some((r, path, total, mode)) = export_done {
            self.status = match r {
                Ok(()) => format!("Exported {path} ({total} frames, {mode})"),
                Err(e) => format!("Export failed: {e}"),
            };
            self.export_job = None;
            if self.exit_after_export {
                eprintln!("{}", self.status);
                std::process::exit(0);
            }
        }
        if self.dirty {
            self.request_render();
        }
        if self.pending_gen.is_some() {
            // keep polling until the in-flight render lands
            ctx.request_repaint_after(Duration::from_millis(8));
        }
        if self.shot.is_some() && !self.shot_pending {
            // keep frames ticking so fade-in animations settle before capture
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if self.frame != self.last_frame {
            self.last_frame = self.frame;
            self.frame_tex = None;
        }
        // screenshot self-test: capture once the first strip is displayed
        if self.shot.is_some() && self.strip.is_some() && !self.shot_pending && self.frame_count > 20 {
            self.shot_pending = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        if self.shot_pending {
            let shot = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = shot {
                if let Some(path) = self.shot.clone() {
                    // ColorImage is premultiplied; undo for a plain PNG
                    let raw = img.as_raw();
                    let mut out = Vec::with_capacity(raw.len());
                    for p in raw.chunks_exact(4) {
                        let a = p[3] as u32;
                        if a == 0 {
                            out.extend_from_slice(&[0, 0, 0, 0]);
                        } else {
                            out.push((p[0] as u32 * 255 / a).min(255) as u8);
                            out.push((p[1] as u32 * 255 / a).min(255) as u8);
                            out.push((p[2] as u32 * 255 / a).min(255) as u8);
                            out.push(p[3]);
                        }
                    }
                    let bmp = Bitmap::from_rgba8(img.width(), img.height(), &out);
                    let _ = bmp.write_png(&path);
                    std::process::exit(0);
                }
            }
        }
        if self.playing {
            let n = self.proj.prefs.preview_frames.max(1);
            let dur = Duration::from_millis((self.proj.prefs.duration.max(10) as u64) / 4);
            if self.last_advance.elapsed() >= dur {
                self.frame = (self.frame + 1) % n;
                self.last_advance = Instant::now();
                self.frame_tex = None;
            }
            ctx.request_repaint_after(dur);
        }

        // keyboard shortcuts (from resources/Shortcuts/*.ini)
        let mut fired: Vec<String> = Vec::new();
        ctx.input_mut(|i| {
            for (action, (m, k)) in &self.shortcuts {
                if i.consume_key(*m, *k) {
                    fired.push(action.clone());
                }
            }
        });
        for action in fired {
            match action.as_str() {
                "undo" => self.undo(),
                "redo" => self.redo(),
                "save" => self.save(None),
                "saveas" => {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Knob", &["knob"]).save_file() {
                        self.save(Some(p.to_string_lossy().into_owned()));
                    }
                }
                "load" => {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Knob", &["knob"]).pick_file() {
                        self.open(p.to_string_lossy().into_owned());
                    }
                }
                "new" => {
                    self.push_undo();
                    self.proj = Project::default();
                    self.file = None;
                    self.touch();
                }
                "export" => self.export("png"),
                "renamelayer" => {
                    self.renaming = Some(self.cur_layer);
                    self.rename_buf = self.proj.layers[self.cur_layer].name.clone();
                    self.rename_focus = true;
                }
                _ => {}
            }
        }

        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                let file = self.lang.tr("file", "File");
                ui.menu_button(file, |ui| {
                    if ui.button(self.lang.tr("new", "New")).clicked() {
                        self.push_undo();
                        self.proj = Project::default();
                        self.file = None;
                        self.touch();
                        ui.close_menu();
                    }
                    if ui.button(self.lang.tr("load", "Open…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Knob", &["knob"]).pick_file() {
                            self.open(p.to_string_lossy().into_owned());
                        }
                        ui.close_menu();
                    }
                    let recent = self.cfg.recent.clone();
                    if !recent.is_empty() {
                        ui.menu_button("Recent", |ui| {
                            for f in recent {
                                if ui.button(&f).clicked() {
                                    self.open(f.clone());
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                    if ui.button(self.lang.tr("save", "Save")).clicked() {
                        self.save(None);
                        ui.close_menu();
                    }
                    if ui.button(self.lang.tr("saveas", "Save As…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Knob", &["knob"]).save_file() {
                            self.save(Some(p.to_string_lossy().into_owned()));
                        }
                        ui.close_menu();
                    }
                    if ui.button("Export strip PNG…").clicked() {
                        self.export("png");
                        ui.close_menu();
                    }
                    if ui.button("Export APNG…").clicked() {
                        self.export("apng");
                        ui.close_menu();
                    }
                    if ui.button("Export animated GIF…").clicked() {
                        self.export("gif");
                        ui.close_menu();
                    }
                    if ui.button("Export frame files…").clicked() {
                        self.export("frames");
                        ui.close_menu();
                    }
                    if ui.button("Export TGA…").clicked() {
                        self.export("tga");
                        ui.close_menu();
                    }
                });
                let edit = self.lang.tr("edit", "Edit");
                ui.menu_button(edit, |ui| {
                    if ui.button(self.lang.tr("undo", "Undo")).clicked() {
                        self.undo();
                        ui.close_menu();
                    }
                    if ui.button(self.lang.tr("redo", "Redo")).clicked() {
                        self.redo();
                        ui.close_menu();
                    }
                });
                ui.menu_button("Language", |ui| {
                    let dir = config::resource_dir().join("Lang");
                    if let Ok(rd) = std::fs::read_dir(dir) {
                        let mut names: Vec<String> = rd
                            .flatten()
                            .filter_map(|e| {
                                let p = e.path();
                                if p.extension().map(|x| x == "ini").unwrap_or(false) {
                                    p.file_stem().map(|s| s.to_string_lossy().into_owned())
                                } else {
                                    None
                                }
                            })
                            .collect();
                        names.sort();
                        for n in names {
                            if ui.selectable_label(self.cfg.lang == n, &n).clicked() {
                                self.cfg.lang = n.clone();
                                self.lang = Lang::load(&n);
                                config::save_config(&self.cfg);
                                ui.close_menu();
                            }
                        }
                    }
                });
                ui.separator();
                ui.checkbox(&mut self.test_icon, "test");
                if ui
                    .checkbox(&mut self.os_view, "oversampled")
                    .on_hover_text("Preview the oversampled render before downscaling to target size")
                    .changed()
                {
                    self.frame_tex = None;
                    self.strip_tex = None;
                }
                ui.checkbox(&mut self.magnifier, "magnifier");
                ui.separator();
                ui.label(format!("render: {:.1} ms", self.render_ms));
                ui.separator();
                ui.checkbox(&mut self.show_strip, "strip");
                ui.add(egui::DragValue::new(&mut self.zoom).range(0.5..=16.0).speed(0.1).prefix("zoom "));
                ui.separator();
                ui.label(&self.status);
            });
        });

        // left: prefs + layers
        egui::SidePanel::left("left").resizable(true).default_width(280.0).show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("leftpanel")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                ui.heading("Output");
                let p = &mut self.proj.prefs;
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label("W");
                    changed |= ui.add(egui::DragValue::new(&mut p.out_w).range(1..=2048)).changed();
                    ui.label("H");
                    changed |= ui.add(egui::DragValue::new(&mut p.out_h).range(1..=2048)).changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Oversample");
                    let mut os = p.oversampling;
                    let old_os = os;
                    egui::ComboBox::from_id_salt("os").selected_text(format!("{}x", 1 << os)).show_ui(ui, |ui| {
                        for i in 0..=3 {
                            ui.selectable_value(&mut os, i, format!("{}x", 1 << i));
                        }
                    });
                    changed |= os != old_os;
                    p.oversampling = os;
                });
                ui.horizontal(|ui| {
                    ui.label("Preview frames");
                    changed |= ui.add(egui::DragValue::new(&mut p.preview_frames).range(1..=1000)).changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Render frames");
                    changed |= ui.add(egui::DragValue::new(&mut p.render_frames).range(1..=1000)).changed();
                });
                let mut horz = p.alignhorz != 0;
                changed |= ui.checkbox(&mut horz, "Horizontal strip").changed();
                p.alignhorz = horz as i32;
                if changed {
                    self.touch();
                }
                ui.separator();
                ui.heading("Layers");
                let n = self.proj.layers.len();
                let mut op: Option<&str> = None;
                let mut sel = self.cur_layer;
                egui::ScrollArea::vertical()
                    .id_salt("layerlist")
                    .max_height(self.layer_list_h)
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        for i in 0..n {
                    let (vis0, solo0, name) = {
                        let ly = &self.proj.layers[i];
                        let name = if ly.name.is_empty() {
                            format!("{} {}", i + 1, PRIM_TYPES[ly.prim_type().clamp(0, 15) as usize])
                        } else {
                            ly.name.clone()
                        };
                        (ly.visible, ly.solo, name)
                    };
                    ui.horizontal(|ui| {
                        if let Some((ta, tb)) = self.thumbs.get(i) {
                            ui.add(egui::Image::new(ta).fit_to_exact_size(egui::vec2(20.0, 20.0)));
                            ui.add(egui::Image::new(tb).fit_to_exact_size(egui::vec2(20.0, 20.0)));
                        }
                        let mut vis = vis0;
                        if ui.checkbox(&mut vis, "").changed() {
                            self.push_undo();
                            self.proj.layers[i].visible = vis;
                            self.touch();
                        }
                        let mut solo = solo0;
                        if ui.toggle_value(&mut solo, "S").changed() {
                            self.push_undo();
                            self.proj.layers[i].solo = solo;
                            self.touch();
                        }
                        if self.renaming == Some(i) {
                            let id = egui::Id::new(("layerrename", i));
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.rename_buf)
                                    .id(id)
                                    .desired_width(ui.available_width()),
                            );
                            if self.rename_focus {
                                r.request_focus();
                                self.rename_focus = false;
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                self.renaming = None;
                            } else if r.lost_focus() {
                                self.push_undo();
                                self.proj.layers[i].name = self.rename_buf.trim().to_string();
                                self.renaming = None;
                            }
                        } else {
                            let r = ui.add(egui::SelectableLabel::new(sel == i, name));
                            if r.clicked() {
                                sel = i;
                            }
                            if r.double_clicked() {
                                self.renaming = Some(i);
                                self.rename_buf = self.proj.layers[i].name.clone();
                                self.rename_focus = true;
                            }
                        }
                    });
                        }
                    });
                // drag grip to resize the layer list height
                let (grip, gr) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::drag());
                ui.painter().line(
                    vec![grip.left_center(), grip.right_center()],
                    egui::Stroke::new(1.0, egui::Color32::from_gray(70)),
                );
                let gr = gr.on_hover_cursor(egui::CursorIcon::ResizeVertical);
                if gr.dragged() {
                    self.layer_list_h = (self.layer_list_h + gr.drag_delta().y).clamp(60.0, 800.0);
                }
                self.cur_layer = sel.min(n.saturating_sub(1));
                ui.horizontal(|ui| {
                    if ui.button("+").on_hover_text("Add layer").clicked() {
                        op = Some("add");
                    }
                    if ui.button("⧉").on_hover_text("Duplicate").clicked() {
                        op = Some("dup");
                    }
                    if ui.button("🗑").on_hover_text("Delete").clicked() {
                        op = Some("del");
                    }
                    if ui.button("↑").clicked() {
                        op = Some("up");
                    }
                    if ui.button("↓").clicked() {
                        op = Some("down");
                    }
                    if ui.button("✎").on_hover_text("Rename layer (F2 or double-click name)").clicked() {
                        self.renaming = Some(self.cur_layer);
                        self.rename_buf = self.proj.layers[self.cur_layer].name.clone();
                        self.rename_focus = true;
                    }
                });
                if let Some(op) = op {
                    self.push_undo();
                    let i = self.cur_layer;
                    match op {
                        "add" => {
                            self.proj.layers.insert(i + 1, knobman_core::Layer::new());
                            self.cur_layer = i + 1;
                        }
                        "dup" => {
                            let l = self.proj.layers[i].clone();
                            self.proj.layers.insert(i + 1, l);
                            self.cur_layer = i + 1;
                        }
                        "del" => {
                            self.proj.layers.remove(i);
                            if self.proj.layers.is_empty() {
                                self.proj.layers.push(knobman_core::Layer::new());
                            }
                            self.cur_layer = i.min(self.proj.layers.len() - 1);
                        }
                        "up" => {
                            if i > 0 {
                                self.proj.layers.swap(i, i - 1);
                                self.cur_layer = i - 1;
                            }
                        }
                        "down" => {
                            if i + 1 < self.proj.layers.len() {
                                self.proj.layers.swap(i, i + 1);
                                self.cur_layer = i + 1;
                            }
                        }
                        _ => {}
                    }
                    self.touch();
                }
                ui.separator();
                egui::CollapsingHeader::new(self.lang.tr("layerpreview", "Layer preview"))
                    .id_salt("layerpreview")
                    .default_open(true)
                    .show(ui, |ui| {
                        if let Some((ta, tb)) = self.thumbs.get(self.cur_layer) {
                            let w = ((ui.available_width() - 10.0) * 0.5).max(48.0);
                            let cx = self.proj.layers[self.cur_layer].eff.f("RotCenterX1");
                            let cy = self.proj.layers[self.cur_layer].eff.f("RotCenterY1");
                            ui.horizontal_top(|ui| {
                                for (t, label) in [(ta, "start"), (tb, "end")] {
                                    ui.vertical(|ui| {
                                        let ts = t.size_vec2();
                                        let h = w * ts.y / ts.x.max(1.0);
                                        let r = ui.add(
                                            egui::Image::new(t)
                                                .fit_to_exact_size(egui::vec2(w, h))
                                                .sense(egui::Sense::hover()),
                                        );
                                        if cx != 0.0 || cy != 0.0 {
                                            let p = r.rect.min
                                                + egui::vec2(
                                                    r.rect.width() * (0.5 + cx as f32 / 100.0),
                                                    r.rect.height() * (0.5 - cy as f32 / 100.0),
                                                );
                                            let stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(255, 80, 80));
                                            ui.painter().line(vec![p + egui::vec2(-5.0, 0.0), p + egui::vec2(5.0, 0.0)], stroke);
                                            ui.painter().line(vec![p + egui::vec2(0.0, -5.0), p + egui::vec2(0.0, 5.0)], stroke);
                                        }
                                        ui.label(label);
                                    });
                                }
                            });
                        }
                    });
                ui.separator();
                ui.heading("Animation curves");
                if curve_ui(ui, self) {
                    self.touch();
                }
            });
        });

        // right: parameters
        egui::SidePanel::right("right").resizable(true).default_width(300.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.proj.layers.is_empty() {
                    return;
                }
                let idx = self.cur_layer;
                ui.heading(self.lang.tr("primitive", "Primitive"));
                let mut changed = false;
                // primitive type + color first
                for d in PRIM_DEFS.iter().filter(|d| d.group == "Primitive") {
                    let mut map = self.proj.layers[idx].prim.clone();
                    let proj_clone = self.proj.clone();
                    if param_ui(ui, &mut map, d, &mut self.undo, &proj_clone) {
                        changed = true;
                    }
                    self.proj.layers[idx].prim = map;
                }
                // image / texture loading side-effects
                let file = self.proj.layers[idx].prim.s("PrimFile");
                if !file.is_empty() {
                    let need = self.proj.layers[idx].image.is_none();
                    if need {
                        if let Some(b) = Bitmap::load(&file) {
                            self.proj.layers[idx].image = Some(Arc::new(b));
                            changed = true;
                        }
                    }
                }
                let texname = self.proj.layers[idx].prim.s("PrimTextureFile");
                if !texname.is_empty() && self.proj.layers[idx].texture.is_none() {
                    if let Some(b) = Bitmap::load(&texname) {
                        self.proj.layers[idx].texture =
                            Some(Arc::new(knobman_core::tex::Tex::new(b, texname.clone())));
                        changed = true;
                    }
                }
                let ptype = self.proj.layers[idx].prim_type();
                if ptype == 15 {
                    egui::CollapsingHeader::new("Shape editor")
                        .id_salt("prim-shape-editor")
                        .default_open(self.open_groups.contains("Shape editor"))
                        .show(ui, |ui| {
                        if shape_ui(ui, self) {
                            self.touch();
                        }
                    });
                }
                for group in ["Shape", "Lighting", "Texture", "Image", "Text"] {
                    let defs: Vec<&ParamDef> = PRIM_DEFS
                        .iter()
                        .filter(|d| d.group == group && d.types & (1 << ptype) != 0)
                        .collect();
                    if defs.is_empty() {
                        continue;
                    }
                    egui::CollapsingHeader::new(group)
                        .id_salt(("prim", group))
                        .default_open(self.open_groups.contains(group))
                        .show(ui, |ui| {
                        for d in defs {
                            let mut map = self.proj.layers[idx].prim.clone();
                            let proj_clone = self.proj.clone();
                            if param_ui(ui, &mut map, d, &mut self.undo, &proj_clone) {
                                changed = true;
                            }
                            self.proj.layers[idx].prim = map;
                        }
                    });
                }
                ui.separator();
                ui.heading(self.lang.tr("effects", "Effects"));
                for group in EFF_GROUPS {
                    let defs: Vec<&ParamDef> = EFF_DEFS.iter().filter(|d| d.group == *group).collect();
                    // animated from/to/curve triplets rendered as single rows
                    let trips: Vec<(&str, &str, &str)> = EFF_ANIM_TABLE
                        .iter()
                        .filter(|(_, f, _, _, _)| {
                            knobman_core::params::def(f).map(|d| d.group == *group).unwrap_or(false)
                        })
                        .map(|(a, f, t, _, _)| (*a, *f, *t))
                        .collect();
                    let consumed: std::collections::HashSet<&str> =
                        trips.iter().flat_map(|(a, f, t)| [*a, *f, *t]).collect();
                    let subs: &[&str] = match *group {
                        "Transform" => &["Zoom", "Offset", "RotateAt"],
                        "Mask" => &["Mask 1", "Mask 2", "Frame"],
                        _ => &[],
                    };
                    egui::CollapsingHeader::new(*group)
                        .id_salt(("eff", *group))
                        .default_open(self.open_groups.contains(*group))
                        .show(ui, |ui| {
                            if subs.is_empty() {
                                render_eff_defs(ui, self, idx, &defs, &trips, &consumed, &mut changed);
                            } else {
                                for sub in subs {
                                    egui::CollapsingHeader::new(*sub)
                                        .id_salt(("effsub", *group, *sub))
                                        .default_open(true)
                                        .show(ui, |ui| {
                                            let mut sdefs: Vec<&ParamDef> = defs
                                                .iter()
                                                .copied()
                                                .filter(|d| {
                                                    knobman_core::params::eff_sub(group, d.key) == Some(sub)
                                                })
                                                .collect();
                                            // enable-gated visibility, like the original EffPanel
                                            let ena = match *sub {
                                                "Mask 1" => Some("UseMask"),
                                                "Mask 2" => Some("UseMask2"),
                                                "Frame" => Some("UseFMask"),
                                                _ => None,
                                            };
                                            if let Some(ena) = ena {
                                                if let Some(pos) = sdefs.iter().position(|d| d.key == ena) {
                                                    let d = sdefs.remove(pos);
                                                    render_eff_defs(ui, self, idx, &[d], &trips, &consumed, &mut changed);
                                                }
                                                let v = self.proj.layers[idx].eff.i(ena);
                                                if *sub == "Frame" {
                                                    if v == 0 {
                                                        return;
                                                    }
                                                    sdefs.retain(|d| {
                                                        if v == 1 {
                                                            d.key != "FMaskBits"
                                                        } else {
                                                            d.key == "FMaskBits"
                                                        }
                                                    });
                                                } else if v == 0 {
                                                    return;
                                                }
                                            }
                                            render_eff_defs(ui, self, idx, &sdefs, &trips, &consumed, &mut changed);
                                        });
                                }
                            }
                        });
                }
                if changed {
                    self.touch();
                }
            });
        });

        // center: preview
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                let n = self.proj.prefs.preview_frames.max(1);
                if ui.button(if self.playing { "⏸" } else { "▶" }).clicked() {
                    self.playing = !self.playing;
                }
                ui.add(egui::Slider::new(&mut self.frame, 0..=n - 1).text("frame"));
                ui.label(format!("{}/{}", self.frame + 1, n));
                let mut rgb = [
                    self.proj.prefs.bkcolor.r as u8,
                    self.proj.prefs.bkcolor.g as u8,
                    self.proj.prefs.bkcolor.b as u8,
                ];
                if ui
                    .color_edit_button_srgb(&mut rgb)
                    .on_hover_text("Preview background (display only — exports stay transparent)")
                    .changed()
                {
                    self.push_undo();
                    self.proj.prefs.bkcolor = Col::rgb(rgb[0] as i32, rgb[1] as i32, rgb[2] as i32);
                    self.touch();
                }
                if pipette_button(ui, self.pipette).clicked() {
                    self.pipette = !self.pipette;
                }
            });
            ui.separator();
            egui::ScrollArea::both().show(ui, |ui| {
                if let Some(fb) = self.frame_bitmap() {
                    if self.frame_tex.is_none() {
                        self.frame_tex = Some(Self::texture(ctx, "frame", &fb));
                    }
                    if let Some(t) = &self.frame_tex {
                        let size = egui::vec2(fb.w as f32 * self.zoom, fb.h as f32 * self.zoom);
                        paint_preview_bg(ui, size, self.proj.prefs.bkcolor);
                        let r = ui.add(egui::Image::new(t).fit_to_exact_size(size).sense(egui::Sense::click()));
                        if self.pipette && r.clicked() {
                            if let Some(p) = r.interact_pointer_pos() {
                                let u = ((p.x - r.rect.left()) / r.rect.width()).clamp(0.0, 0.999);
                                let v = ((p.y - r.rect.top()) / r.rect.height()).clamp(0.0, 0.999);
                                let x = (u * fb.w as f32) as usize;
                                let y = (v * fb.h as f32) as usize;
                                let c = knobman_core::Col::from_argb(fb.get_pix(x, y));
                                self.push_undo();
                                let idx = self.cur_layer;
                                self.proj.layers[idx].prim.set(
                                    "Color",
                                    knobman_core::params::ParamValue::C(knobman_core::Col::rgb(c.r, c.g, c.b)),
                                );
                                self.touch();
                            }
                        }
                        if self.magnifier && r.hovered() {
                            if let Some(p) = r.hover_pos() {
                                let u = ((p.x - r.rect.left()) / r.rect.width()).clamp(0.0, 0.999);
                                let v = ((p.y - r.rect.top()) / r.rect.height()).clamp(0.0, 0.999);
                                let x = (u * fb.w as f32) as usize;
                                let y = (v * fb.h as f32) as usize;
                                egui::Area::new(egui::Id::new("magnifier"))
                                    .fixed_pos(p + egui::vec2(20.0, 20.0))
                                    .show(ctx, |ui| {
                                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                                            let cell = 10.0;
                                            let (rect, _) = ui.allocate_exact_size(
                                                egui::vec2(cell * 9.0, cell * 9.0),
                                                egui::Sense::hover(),
                                            );
                                            for dy in 0..9i32 {
                                                for dx in 0..9i32 {
                                                    let sx = (x as i32 + dx - 4).clamp(0, fb.w as i32 - 1) as usize;
                                                    let sy = (y as i32 + dy - 4).clamp(0, fb.h as i32 - 1) as usize;
                                                    let c = fb.get_pix(sx, sy);
                                                    let col = egui::Color32::from_rgba_unmultiplied(
                                                        ((c >> 16) & 255) as u8,
                                                        ((c >> 8) & 255) as u8,
                                                        (c & 255) as u8,
                                                        ((c >> 24) & 255) as u8,
                                                    );
                                                    ui.painter().rect_filled(
                                                        egui::Rect::from_min_size(
                                                            rect.min + egui::vec2(dx as f32 * cell, dy as f32 * cell),
                                                            egui::vec2(cell, cell),
                                                        ),
                                                        0.0,
                                                        col,
                                                    );
                                                }
                                            }
                                            let c = knobman_core::Col::from_argb(fb.get_pix(x, y));
                                            ui.label(format!("{} ({},{})", c.hex_string(), x, y));
                                        });
                                    });
                            }
                        }
                    }
                }
                if self.show_strip {
                    ui.separator();
                    if let Some(strip) = self.disp_strip().cloned() {
                        if self.strip_tex.is_none() {
                            self.strip_tex = Some(Self::texture(ctx, "strip", &strip));
                        }
                        if let Some(t) = &self.strip_tex {
                            // strip is always 1:1; zoom applies to the main preview only
                            let size = egui::vec2(strip.w as f32, strip.h as f32);
                            paint_preview_bg(ui, size, self.proj.prefs.bkcolor);
                            ui.add(egui::Image::new(t).fit_to_exact_size(size));
                        }
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Palette");
                for i in 0..24 {
                    let c = self.proj.pal[i];
                    let col = if c >= 0 {
                        egui::Color32::from_rgb(((c >> 16) & 255) as u8, ((c >> 8) & 255) as u8, (c & 255) as u8)
                    } else {
                        egui::Color32::from_gray(40)
                    };
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
                    ui.painter().rect_filled(r, 2.0, col);
                    ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0, egui::Color32::from_gray(70)), egui::StrokeKind::Inside);
                    if resp.clicked() && c >= 0 {
                        self.push_undo();
                        let idx = self.cur_layer;
                        self.proj.layers[idx].prim.set(
                            "Color",
                            knobman_core::params::ParamValue::C(knobman_core::Col::rgb((c >> 16) & 255, (c >> 8) & 255, c & 255)),
                        );
                        self.touch();
                    }
                    if resp.secondary_clicked() {
                        self.push_undo();
                        let cc = self.proj.layers[self.cur_layer].prim.col("Color");
                        self.proj.pal[i] = (cc.r << 16) | (cc.g << 8) | cc.b;
                    }
                }
                ui.label("(click apply · right-click store)");
            });
        });

        // floating test icon: animated knob, drag vertically to scrub frames
        if self.test_icon {
            let fb = self.frame_bitmap();
            let n = self.proj.prefs.preview_frames.max(1);
            let vw = self.proj.prefs.out_w.max(1) as f32;
            let vh = self.proj.prefs.out_h.max(1) as f32;
            let mut frame = self.frame;
            let mut close = false;
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("knobman-test"),
                egui::ViewportBuilder::default()
                    .with_title("Test")
                    .with_inner_size([vw + 24.0, vh + 24.0])
                    .with_always_on_top(),
                |ctx, _| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.centered_and_justified(|ui| {
                            if let Some(fb) = &fb {
                                let t = Self::texture(ctx, "testframe", fb);
                                let r = ui.add(
                                    egui::Image::new(&t)
                                        .fit_to_exact_size(egui::vec2(vw, vh))
                                        .sense(egui::Sense::drag()),
                                );
                                if r.dragged() {
                                    let d = r.drag_delta();
                                    frame = (frame - (d.y / 4.0) as i32).rem_euclid(n);
                                }
                            }
                        });
                    });
                    if ctx.input(|i| i.viewport().close_requested()) {
                        close = true;
                    }
                },
            );
            self.frame = frame;
            if close {
                self.test_icon = false;
            }
        }

        // export progress dialog (original shows a progress bar while rendering)
        if let Some(job) = &mut self.export_job {
            let cancel = job.cancel.clone();
            egui::Window::new("Exporting…")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_min_width(280.0);
                    ui.label(format!("{} → {}", job.mode, job.path));
                    let frac = if job.total > 0 {
                        job.done as f32 / job.total as f32
                    } else {
                        0.0
                    };
                    ui.add(egui::ProgressBar::new(frac).show_percentage());
                    ui.horizontal(|ui| {
                        ui.label(&job.stage);
                        if ui.button("Cancel").clicked() {
                            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                    });
                });
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.cfg.zoom = self.zoom;
        self.cfg.show_strip = self.show_strip;
        config::save_config(&self.cfg);
    }
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_title("KnobMan-RS"),
        ..Default::default()
    };
    eframe::run_native("KnobMan-RS", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

/// Add a system CJK font as fallback so ja/zh language files render.
fn install_cjk(ctx: &egui::Context) {
    let Some(bytes) = cjk_font_bytes() else { return };
    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert("cjk".to_owned(), egui::FontData::from_owned(bytes).into());
    for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(fam).or_default().push("cjk".to_owned());
    }
    ctx.set_fonts(fonts);
}

#[cfg(unix)]
fn cjk_font_bytes() -> Option<Vec<u8>> {
    let o = std::process::Command::new("fc-match")
        .arg("-f")
        .arg("%{file}")
        .arg(":lang=ja")
        .output()
        .ok()?;
    let path = String::from_utf8_lossy(&o.stdout).trim().to_string();
    if path.is_empty() {
        return None;
    }
    std::fs::read(&path).ok()
}

#[cfg(windows)]
fn cjk_font_bytes() -> Option<Vec<u8>> {
    // first face of each collection is a CJK face (YaHei / Yu Gothic / Malgun)
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    for f in [
        "msyh.ttc",
        "msyh.ttf",
        "YuGothic.ttc",
        "yugothm.ttc",
        "meiryo.ttc",
        "malgun.ttf",
        "simsun.ttc",
    ] {
        let p = std::path::Path::new(&windir).join("Fonts").join(f);
        if let Ok(b) = std::fs::read(&p) {
            return Some(b);
        }
    }
    None
}

#[cfg(not(any(unix, windows)))]
fn cjk_font_bytes() -> Option<Vec<u8>> {
    None
}
