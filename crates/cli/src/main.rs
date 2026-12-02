//! Headless knob renderer: .knob -> PNG strip (batch-capable).

use knobman_core::{export, profile, render, Bitmap};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--probe-metrics") {
        let name = &args[2];
        let size: f32 = args[3].parse().unwrap();
        let s = &args[4];
        let f = knobman_core::font::get_font(name, false, false).expect("font");
        let (buf, (w, asc, desc)) = knobman_core::font::render_text(&f, s, size, knobman_core::Col::rgb(255, 255, 255));
        println!(
            "ascent={asc} descent={desc} space={} width={w} buflen={}",
            knobman_core::font::char_width(&f, ' ', size),
            buf.len()
        );
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("--probe-hilight") {
        let src = &args[2];
        let out = &args[3];
        let p: Vec<f64> = args[4..9].iter().map(|s| s.parse().unwrap()).collect();
        let mut bmp = Bitmap::load(src).expect("src");
        knobman_core::eff::hilight(&mut bmp, p[0], p[1], p[2], p[3], p[4]);
        bmp.write_png(out).unwrap();
        println!("ok");
        return;
    }
    if args.len() < 2 {
        eprintln!("usage: knobman <file.knob> [out.png] [--frames N] [--render]");
        std::process::exit(1);
    }
    let path = &args[1];
    let mut out = args.get(2).filter(|s| !s.starts_with("--")).cloned();
    let mut frames_override: Option<i32> = None;
    let mut use_render_frames = false;
    let mut sets: Vec<(usize, String, String)> = Vec::new();
    let mut pix: Option<(usize, usize)> = None;
    let mut probe_hilight: Option<(String, String, Vec<f64>)> = None;
    let mut probe_layer: Option<(usize, String)> = None;
    let mut probe_frame: Option<String> = None;
    let mut anim_mode: Option<String> = None;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--frames" => {
                i += 1;
                frames_override = args.get(i).and_then(|s| s.parse().ok());
            }
            "--render" => use_render_frames = true,
            "--set" => {
                i += 1;
                if let Some(spec) = args.get(i) {
                    let p: Vec<&str> = spec.splitn(3, ':').collect();
                    if p.len() == 3 {
                        sets.push((p[0].parse().unwrap_or(0), p[1].to_string(), p[2].to_string()));
                    }
                }
            }
            "--pix" => {
                i += 1;
                if let Some(spec) = args.get(i) {
                    let p: Vec<&str> = spec.split(',').collect();
                    if p.len() == 2 {
                        pix = Some((p[0].parse().unwrap_or(0), p[1].parse().unwrap_or(0)));
                    }
                }
            }
            "--probe-hilight" => {
                probe_hilight = Some((
                    args[i + 1].clone(),
                    args[i + 2].clone(),
                    args[i + 3..i + 8].iter().map(|s| s.parse().unwrap()).collect::<Vec<f64>>(),
                ));
                i += 7;
            }
            "--probe-layer" => {
                probe_layer = Some((args[i + 1].parse().unwrap(), args[i + 2].clone()));
                i += 2;
            }
            "--probe-frame" => {
                probe_frame = Some(args[i + 1].clone());
                i += 1;
            }
            "--apng" => anim_mode = Some("apng".to_string()),
            "--gif" => anim_mode = Some("gif".to_string()),
            "--split" => anim_mode = Some("frames".to_string()),
            _ => {}
        }
        i += 1;
    }

    let t0 = Instant::now();
    let mut proj = match profile::load_project(path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("load error: {e}");
            std::process::exit(1);
        }
    };
    if std::env::var("KNOB_DEBUG").is_ok() {
        eprintln!("layers: {}", proj.layers.len());
        for (i, ly) in proj.layers.iter().enumerate() {
            eprintln!(
                "  [{i}] type={} visible={} color={:?} zoom1={} emboss={} spec={}",
                ly.prim_type(),
                proj.layer_visible(i),
                ly.prim.col("Color"),
                ly.eff.f("Zoom1"),
                ly.prim.f("PrimEmboss"),
                ly.prim.f("PrimSpecular")
            );
        }
    }
    if let Some((src, out, p)) = probe_hilight {
        let mut bmp = Bitmap::load(&src).expect("src");
        knobman_core::eff::hilight(&mut bmp, p[0], p[1], p[2], p[3], p[4]);
        bmp.write_png(&out).unwrap();
        println!("ok");
        return;
    }
    if let Some(out) = probe_frame {
        let w = proj.prefs.width();
        let h = proj.prefs.height();
        let total = proj.prefs.preview_frames - 1;
        let dest = render::render_frame(&proj, 0, total, w, h);
        dest.write_png(&out).unwrap();
        println!("ok");
        return;
    }
    if let Some((idx, out)) = probe_layer {
        let w = proj.prefs.width();
        let h = proj.prefs.height();
        let mut dest = Bitmap::new(w, h);
        let total = proj.prefs.preview_frames - 1;
        render::render_layer_frame(&proj, idx, &mut dest, true, 0, 0, w, h, 0, total);
        dest.write_png(&out).unwrap();
        println!("ok");
        return;
    }
    for (li, key, val) in &sets {
        if let Some(ly) = proj.layers.get_mut(*li) {
            if knobman_core::params::def(key).is_some() {
                let is_prim = knobman_core::params::PRIM_DEFS.iter().any(|d| d.key == key);
                let map = if is_prim { &mut ly.prim } else { &mut ly.eff };
                if let Ok(v) = val.parse::<f64>() {
                    if val.contains('.') {
                        map.set_f(key, v);
                    } else {
                        map.set_i(key, v as i32);
                    }
                } else {
                    map.set_s(key, val);
                }
            }
        }
    }
    let frames = frames_override.unwrap_or(if use_render_frames {
        proj.prefs.render_frames
    } else {
        proj.prefs.preview_frames
    });
    let w = proj.prefs.width();
    let h = proj.prefs.height();
    let strip = render::render_strip(&proj, frames, w, h, proj.prefs.alignhorz != 0);
    if std::env::var("KNOB_DEBUG").is_ok() {
        let nonzero = strip.px.iter().filter(|&&p| p != 0).count();
        eprintln!("strip nonzero pixels: {nonzero}/{}", strip.px.len());
    }
    let strip = render::decimate_strip(&strip, proj.prefs.oversampling);
    if let Some((x, y)) = pix {
        if x < strip.w && y < strip.h {
            let c = knobman_core::Col::from_argb(strip.get_pix(x, y));
            println!("pix({x},{y}) = rgba({},{},{},{})", c.r, c.g, c.b, c.a);
        }
    }
    let t1 = Instant::now();

    let out = out.unwrap_or_else(|| {
        let p = std::path::Path::new(path);
        format!("{}.png", p.file_stem().unwrap().to_string_lossy())
    });
    let p = &proj.prefs;
    match anim_mode.as_deref() {
        Some("apng") => {
            knobman_core::anim::write_apng(&out, &strip, frames as usize, p.alignhorz != 0, p.loop_, p.duration, p.bidir != 0).unwrap();
        }
        Some("gif") => {
            knobman_core::anim::write_gif(&out, &strip, frames as usize, p.alignhorz != 0, p.loop_, p.duration, p.bidir != 0).unwrap();
        }
        Some("frames") => {
            knobman_core::anim::write_frames(&out, &strip, frames as usize, p.alignhorz != 0, "png").unwrap();
        }
        _ => {
            if let Err(e) = strip.write_png(&out) {
                eprintln!("write error: {e}");
                std::process::exit(1);
            }
        }
    }
    println!(
        "{path}: {}x{} x{} frames -> {out} (render {:?}, total {:?})",
        strip.w,
        strip.h,
        frames,
        t1 - t0,
        t1.elapsed() + (t1 - t0)
    );
    let _ = export::encode_png;
}
