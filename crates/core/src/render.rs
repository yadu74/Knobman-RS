//! Frame / strip rendering — port of JKnobMan `Layer.RenderFrame` + `Render.exec`,
//! with parallel frame rendering (rayon) for speed.

use crate::bitmap::Bitmap;
use crate::eff::EffCtx;
use crate::model::Project;
use crate::primitive::PrimCtx;
use rayon::prelude::*;

/// Size of the primitive's own bitmap (Primitive.SetSize).
fn prim_size(ly: &crate::model::Layer, w: usize, h: usize) -> (usize, usize) {
    if ly.prim_type() == 1 && ly.prim.i("AutoFit") == 0 {
        if let Some(img) = ly.image.as_deref() {
            let mut isw = img.w;
            let mut ish = img.h;
            let n = ly.prim.i("PrimFrames");
            if n > 1 {
                if ly.prim.i("PrimAlign") == 1 {
                    isw /= n as usize;
                } else {
                    ish /= n as usize;
                }
            }
            return (isw.max(1), ish.max(1));
        }
    }
    (w, h)
}

/// Port of Layer.RenderFrame.
pub fn render_layer_frame(
    proj: &Project,
    layer_idx: usize,
    dest: &mut Bitmap,
    add: bool,
    dx: usize,
    dy: usize,
    dw: usize,
    dh: usize,
    frame: i32,
    total: i32,
) {
    let ly = &proj.layers[layer_idx];
    let e = &ly.eff;
    let fmaskena = e.i("UseFMask");
    if fmaskena == 1 {
        let f = if total > 0 { (frame * 100) as f64 / total as f64 } else { 0.0 };
        if f < e.f("FMaskStart") || f > e.f("FMaskStop") {
            return;
        }
    }
    if fmaskena == 2 {
        let bits = e.s("FMaskBits");
        let l = bits.len() as i32;
        if l > 0 && total > 0 {
            let mut p = (frame as f64 / total as f64 * l as f64) as i32;
            if p >= l {
                p = l - 1;
            }
            if p >= 0 && bits.as_bytes()[p as usize] == b'0' {
                return;
            }
        }
    }
    let unfold = e.i("Unfold") != 0;
    let animstep = e.i("AnimStep");
    let (total_frame, start_frame, end_frame) = if unfold {
        if animstep == 0 {
            (total + 1, 0, total)
        } else {
            (animstep, 0, animstep - 1)
        }
    } else if animstep == 0 {
        (total + 1, frame, frame)
    } else if total > 0 {
        (animstep, frame * (animstep - 1) / total, frame * (animstep - 1) / total)
    } else {
        (animstep, 0, 0)
    };

    let (pw, ph) = prim_size(ly, dw, dh);
    let pctx = PrimCtx::new(ly, pw, ph);
    let ectx = EffCtx { ly, curves: &proj.curves };
    let anim = ly.prim_check_anim();
    let mut prim_bmp = Bitmap::new(pw, ph);
    if !anim {
        pctx.render(&mut prim_bmp, 0, 2);
    }
    for fr in start_frame..=end_frame {
        if anim {
            pctx.render(&mut prim_bmp, fr, total_frame);
        }
        let r = if total_frame <= 1 {
            0.0
        } else {
            fr as f64 / (total_frame - 1) as f64
        };
        ectx.apply(&prim_bmp, dest, add, dx, dy, dw, dh, r);
    }
}

/// Render one full frame (all visible layers) into a w*h bitmap.
pub fn render_frame(proj: &Project, frame: i32, total: i32, w: usize, h: usize) -> Bitmap {
    let mut bmp = Bitmap::new(w, h);
    for i in 0..proj.layers.len() {
        if proj.layer_visible(i) {
            render_layer_frame(proj, i, &mut bmp, true, 0, 0, w, h, frame, total);
        }
    }
    bmp
}

/// Render the whole strip. Frames are independent → rendered in parallel.
pub fn render_strip(proj: &Project, frames: i32, w: usize, h: usize, alignhorz: bool) -> Bitmap {
    let frames = frames.max(1);
    let (sw, sh) = if alignhorz {
        (w * frames as usize, h)
    } else {
        (w, h * frames as usize)
    };
    let mut strip = Bitmap::new(sw, sh);
    let cells: Vec<(usize, Bitmap)> = (0..frames)
        .into_par_iter()
        .map(|f| {
            let bmp = render_frame(proj, f, frames - 1, w, h);
            (f as usize, bmp)
        })
        .collect();
    for (f, bmp) in cells {
        let (dx, dy) = if alignhorz { (w * f, 0) } else { (0, h * f) };
        for y in 0..h {
            for x in 0..w {
                strip.set_pix(dx + x, dy + y, bmp.get_pix(x, y));
            }
        }
    }
    strip
}

/// Downsample an oversampled strip to output size (area averaging).
pub fn decimate_strip(strip: &Bitmap, oversampling: i32) -> Bitmap {
    if oversampling <= 0 {
        return strip.clone();
    }
    let f = 1usize << oversampling;
    let w = strip.w / f;
    let h = strip.h / f;
    let mut out = Bitmap::new(w.max(1), h.max(1));
    let (ow, oh) = (out.w, out.h);
    strip.decimate_to(&mut out, 0, 0, ow, oh, 0, 0, strip.w, strip.h);
    out
}
