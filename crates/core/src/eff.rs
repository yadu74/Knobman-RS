//! Layer effects — faithful port of JKnobMan `Eff.java`
//! (transform, color conv, masks, shadows, highlight, compositing).

use crate::bitmap::Bitmap;
use crate::col::Col;
use crate::curve::AnimCurve;
use crate::matrix::XYMatrix;
use crate::model::Layer;

pub struct EffCtx<'a> {
    pub ly: &'a Layer,
    pub curves: &'a [AnimCurve; 8],
}

impl<'a> EffCtx<'a> {
    fn f(&self, k: &str) -> f64 {
        self.ly.eff.f(k)
    }
    fn i(&self, k: &str) -> i32 {
        self.ly.eff.i(k)
    }

    fn anim(&self, from: f64, to: f64, ratio: f64, curve: i32) -> f64 {
        match curve {
            0 => from,
            1 => from + (to - from) * ratio,
            _ => {
                let idx = (curve - 2).clamp(0, 7) as usize;
                from + (to - from) * self.curves[idx].get_val(ratio)
            }
        }
    }

    pub fn apply(
        &self,
        src: &Bitmap,
        dest: &mut Bitmap,
        add: bool,
        dx: usize,
        dy: usize,
        dw: usize,
        dh: usize,
        r: f64,
    ) {
        let e = &self.ly.eff;
        let zoomx = self.anim(e.f("Zoom1"), e.f("Zoom2"), r, e.i("ZoomXAnim"));
        let mut zoomy = self.anim(e.f("ZoomY1"), e.f("ZoomY2"), r, e.i("ZoomYAnim"));
        if e.i("ZoomXYSepa") == 0 {
            zoomy = zoomx;
        }
        let offx = self.anim(e.f("LayerOffsetX1"), e.f("LayerOffsetX2"), r, e.i("OffXAnim"));
        let offy = self.anim(e.f("LayerOffsetY1"), e.f("LayerOffsetY2"), r, e.i("OffYAnim"));
        let angle = self.anim(e.f("Angle1"), e.f("Angle2"), r, e.i("AngleAnim"));
        let alpha = self.anim(e.f("Alpha1"), e.f("Alpha2"), r, e.i("AlphaAnim"));
        let bright = self.anim(e.f("Brightness1"), e.f("Brightness2"), r, e.i("BrightAnim"));
        let cont = self.anim(e.f("Contrast1"), e.f("Contrast2"), r, e.i("ContrastAnim"));
        let sat = self.anim(e.f("Saturation1"), e.f("Saturation2"), r, e.i("SaturationAnim"));
        let hue = self.anim(e.f("Hue1"), e.f("Hue2"), r, e.i("HueAnim"));
        let mask1start = self.anim(e.f("MaskStart1"), e.f("MaskStart2"), r, e.i("Mask1StartAnim"));
        let mask1stop = self.anim(e.f("MaskStop1"), e.f("MaskStop2"), r, e.i("Mask1StopAnim"));
        let mask2start = self.anim(e.f("Mask2Start1"), e.f("Mask2Start2"), r, e.i("Mask2StartAnim"));
        let mask2stop = self.anim(e.f("Mask2Stop1"), e.f("Mask2Stop2"), r, e.i("Mask2StopAnim"));
        let slightdir = self.anim(e.f("LightDir"), e.f("LightDir2"), r, e.i("SLightDirAnim"));
        let sden = self.anim(e.f("Lighting"), e.f("Lighting2"), r, e.i("SDensityAnim"));
        let dlightdir = self.anim(e.f("LightDirD"), e.f("LightDirD2"), r, e.i("DLightDirAnim"));
        let mut doff = self.anim(e.f("ShadowOffset1"), e.f("ShadowOffset2"), r, e.i("DOffsetAnim"));
        let dden = self.anim(e.f("ShadowDensity1"), e.f("ShadowDensity2"), r, e.i("DDensityAnim"));
        let ddiff = self.anim(e.f("ShadowDiffuse1"), e.f("ShadowDiffuse2"), r, e.i("DDiffuseAnim"));
        let ilightdir = self.anim(e.f("LightDirI"), e.f("LightDirI2"), r, e.i("ILightDirAnim"));
        let mut ioff = self.anim(e.f("IShadowOffset1"), e.f("IShadowOffset2"), r, e.i("IOffsetAnim"));
        let iden = self.anim(e.f("IShadowDensity1"), e.f("IShadowDensity2"), r, e.i("IDensityAnim"));
        let idiff = self.anim(e.f("IShadowDiffuse1"), e.f("IShadowDiffuse2"), r, e.i("IDiffuseAnim"));
        let elightdir = self.anim(e.f("LightDirE"), e.f("LightDirE2"), r, e.i("ELightDirAnim"));
        let eoff = self.anim(e.f("HilightOffset1"), e.f("HilightOffset2"), r, e.i("EOffsetAnim"));
        let eden = self.anim(e.f("HilightDensity1"), e.f("HilightDensity2"), r, e.i("EDensityAnim"));
        if zoomx == 0.0 || zoomy == 0.0 || dw == 0 || dh == 0 {
            return;
        }
        let dzx = 1.0 / zoomx;
        let dzy = 1.0 / zoomy;
        let centerx = e.f("RotCenterX1");
        let centery = e.f("RotCenterY1");

        let mut img_temp = Bitmap::new(dw, dh);
        let mut img_shadow = Bitmap::new(dw, dh);
        let mut img_shadow2 = Bitmap::new(dw, dh);

        let mut mx = XYMatrix::new();
        mx.translate(
            (src.w as f64 - dw as f64) / 2.0,
            (src.h as f64 - dh as f64) / 2.0,
        );
        mx.rotate_at(
            angle,
            (centerx + 50.0) * 0.01 * src.w as f64,
            (50.0 - centery) * 0.01 * src.h as f64,
        );
        mx.translate(-offx * 0.01 * src.w as f64, offy * 0.01 * src.h as f64);
        if e.i("KeepDir") != 0 {
            mx.rotate_at(-angle, src.w as f64 * 0.5, src.h as f64 * 0.5);
        }
        mx.scale_at(dzx * 100.0, dzy * 100.0, src.w as f64 * 0.5, src.h as f64 * 0.5);

        let coldef = Col::rgba(0, 0, 0, 0);
        let w = (((src.w as f64 * 100.0 / dw as f64) * dzx / 2.0)
            .min((src.h as f64 * 100.0 / dh as f64) * dzx / 2.0)) as i32;

        let mask1ena = e.i("UseMask") != 0;
        let mask2ena = e.i("UseMask2") != 0;
        let antialias = e.i("Antialias");

        for y in 0..dh {
            for x in 0..dw {
                let (tx, ty) = mx.transform(x as f64 + 0.5, y as f64 + 0.5);
                let mut px = tx.floor() as i32;
                let mut py = ty.floor() as i32;
                let mut col00;
                if px < -1 || px > src.w as i32 || py < -1 || py > src.h as i32 {
                    col00 = Col::default();
                    col00.conv(bright, cont, sat, hue);
                    img_temp.set_col(x, y, &col00);
                    continue;
                }
                if w >= 2 {
                    let (xstep, ystep) = if w > 10 {
                        let s = (w as f64).sqrt() as i32;
                        (s, s)
                    } else {
                        (1, 1)
                    };
                    let (mut aa, mut rr, mut gg, mut bb, mut cnt) = (0i64, 0i64, 0i64, 0i64, 0i64);
                    let mut yy = -w;
                    while yy <= w {
                        let yyy = py + yy;
                        if yyy >= 0 && yyy < src.h as i32 {
                            let mut xx = -w;
                            while xx <= w {
                                let xxx = px + xx;
                                if xxx >= 0 && xxx < src.w as i32 {
                                    let c = src.get_pix(xxx as usize, yyy as usize);
                                    aa += ((c >> 24) & 0xFF) as i64;
                                    rr += ((c >> 16) & 0xFF) as i64;
                                    gg += ((c >> 8) & 0xFF) as i64;
                                    bb += (c & 0xFF) as i64;
                                    cnt += 1;
                                }
                                xx += xstep;
                            }
                        }
                        yy += ystep;
                    }
                    col00 = if cnt != 0 {
                        Col::rgba((rr / cnt) as i32, (gg / cnt) as i32, (bb / cnt) as i32, (aa / cnt) as i32)
                    } else {
                        Col::default()
                    };
                } else {
                    let fx = tx - 0.5;
                    let fy = ty - 0.5;
                    px = fx.floor() as i32;
                    py = fy.floor() as i32;
                    let get = |xx: i32, yy: i32| -> Col {
                        if xx < 0 || yy < 0 || xx >= src.w as i32 || yy >= src.h as i32 {
                            coldef
                        } else {
                            Col::from_argb(src.get_pix(xx as usize, yy as usize))
                        }
                    };
                    col00 = get(px, py);
                    let col01 = get(px + 1, py);
                    let col10 = get(px, py + 1);
                    let col11 = get(px + 1, py + 1);
                    col00.blend4(&col01, &col10, &col11, fx - px as f64, fy - py as f64);
                }
                col00.conv(bright, cont, sat, hue);
                let dxx = x as f64 + 0.5 - centerx * dw as f64 / 100.0;
                let dyy = y as f64 + 0.5 + centery * dh as f64 / 100.0;
                if antialias == 0 {
                    col00.a = if col00.a >= 128 { 255 } else { 0 };
                }
                let mut rmask1 = 255.0;
                if mask1ena {
                    rmask1 = mask_wipe(
                        e.i("MaskType"), dxx, dyy, dw, dh, mask1start, mask1stop,
                        e.f("MaskGradation"), e.i("MaskGradDir"),
                    );
                }
                if mask2ena {
                    let rmask2 = mask_wipe(
                        e.i("Mask2Type"), dxx, dyy, dw, dh, mask2start, mask2stop,
                        e.f("Mask2Gradation"), e.i("Mask2GradDir"),
                    );
                    rmask1 = if e.i("Mask2Operation") == 0 {
                        rmask1 * rmask2 / 255.0
                    } else {
                        rmask1.max(rmask2)
                    };
                }
                col00.a = (col00.a as f64 * rmask1 / 255.0 * (alpha * 0.01)) as i32;
                img_temp.set_col(x, y, &col00);
            }
        }

        let few = dw.min(dh) as f64 * (eoff + 1.0) / 400.0;
        let rlx = -(slightdir * std::f64::consts::PI / 180.0).sin();
        let rly = (slightdir * std::f64::consts::PI / 180.0).cos();
        if few != 0.0 {
            hilight(&mut img_temp, slightdir, sden, elightdir, few, eden / (40000.0 * few));
        }
        if dden != 0.0 {
            let mut coldef = Col::rgb(0, 0, 0);
            if dden < 0.0 {
                coldef = Col::rgb(255, 255, 255);
            }
            let (mut rlxd, mut rlyd) = (rlx, rly);
            if e.i("LightDirDEn") != 0 {
                rlxd = -(dlightdir * std::f64::consts::PI / 180.0).sin();
                rlyd = (dlightdir * std::f64::consts::PI / 180.0).cos();
            }
            let isd = dden.abs() as i32;
            doff *= dw.min(dh) as f64 / 100.0;
            make_shadow(&mut img_shadow, &img_temp, 0, e.i("ShadowType"), e.f("ShadowGradate"), doff, rlxd, rlyd, isd, coldef);
            diffuse(&mut img_shadow, ddiff);
        }
        if iden != 0.0 {
            let mut coldef = Col::rgb(0, 0, 0);
            if iden < 0.0 {
                coldef = Col::rgb(255, 255, 255);
            }
            let (mut rlxd, mut rlyd) = (rlx, rly);
            if e.i("LightDirIEn") != 0 {
                rlxd = -(ilightdir * std::f64::consts::PI / 180.0).sin();
                rlyd = (ilightdir * std::f64::consts::PI / 180.0).cos();
            }
            let isd = iden.abs() as i32;
            ioff *= dw.min(dh) as f64 / 100.0;
            make_shadow(&mut img_shadow2, &img_temp, 1, 0, 0.0, ioff, rlxd, rlyd, isd, coldef);
            diffuse(&mut img_shadow2, idiff);
        }
        for y in 0..dh {
            if dden != 0.0 {
                if add {
                    for x in 0..dw {
                        let c = Col::from_argb(img_shadow.get_pix(x, y));
                        c.add_pix(dest, dx + x, dy + y);
                    }
                } else {
                    for x in 0..dw {
                        let c = img_shadow.get_pix(x, y);
                        dest.set_pix(dx + x, dy + y, c);
                    }
                }
                for x in 0..dw {
                    let c = Col::from_argb(img_temp.get_pix(x, y));
                    c.add_pix(dest, dx + x, dy + y);
                }
            } else if add {
                for x in 0..dw {
                    let c = Col::from_argb(img_temp.get_pix(x, y));
                    c.add_pix(dest, dx + x, dy + y);
                }
            } else {
                for x in 0..dw {
                    let c = img_temp.get_pix(x, y);
                    dest.set_pix(dx + x, dy + y, c);
                }
            }
            if iden != 0.0 {
                for x in 0..dw {
                    let mut c = Col::from_argb(img_shadow2.get_pix(x, y));
                    c.mul_add_pix(dest, &img_temp, dx + x, dy + y, x, y);
                }
            }
        }
    }
}

/// Eff.Diffuse — separable box blur (raw channel averages).
pub fn diffuse(img: &mut Bitmap, diff: f64) {
    let wx = ((img.w as f64 / 8.0) * diff / 100.0) as i32;
    if wx <= 0 {
        return;
    }
    let w = img.w as i32;
    let h = img.h as i32;
    let mut tmp = Bitmap::new(img.w, img.h);
    for y in 0..h {
        for x in 0..w {
            let (mut aa, mut rr, mut gg, mut bb, mut cnt) = (0i64, 0i64, 0i64, 0i64, 0i64);
            let xxe = (w - 1).min(x + wx);
            for xx in (x - wx).max(0)..=xxe {
                let c = img.get_pix(xx as usize, y as usize);
                aa += ((c >> 24) & 0xFF) as i64;
                rr += ((c >> 16) & 0xFF) as i64;
                gg += ((c >> 8) & 0xFF) as i64;
                bb += (c & 0xFF) as i64;
                cnt += 1;
            }
            tmp.set_pix_argb(x as usize, y as usize, (aa / cnt) as i32, (rr / cnt) as i32, (gg / cnt) as i32, (bb / cnt) as i32);
        }
    }
    for x in 0..w {
        for y in 0..h {
            let (mut aa, mut rr, mut gg, mut bb, mut cnt) = (0i64, 0i64, 0i64, 0i64, 0i64);
            let yye = (h - 1).min(y + wx);
            for yy in (y - wx).max(0)..=yye {
                let c = tmp.get_pix(x as usize, yy as usize);
                aa += ((c >> 24) & 0xFF) as i64;
                rr += ((c >> 16) & 0xFF) as i64;
                gg += ((c >> 8) & 0xFF) as i64;
                bb += (c & 0xFF) as i64;
                cnt += 1;
            }
            img.set_pix_argb(x as usize, y as usize, (aa / cnt) as i32, (rr / cnt) as i32, (gg / cnt) as i32, (bb / cnt) as i32);
        }
    }
}

/// Eff.MakeShadow
#[allow(clippy::too_many_arguments)]
pub fn make_shadow(
    dst: &mut Bitmap,
    src: &Bitmap,
    inside: i32,
    typ: i32,
    grad: f64,
    offset: f64,
    offx_dir: f64,
    offy_dir: f64,
    isd: i32,
    mut coldef: Col,
) {
    let foffx = offx_dir * offset;
    let foffy = offy_dir * offset;
    let mut iloop = if typ == 0 { 1 } else { offset as i32 };
    if iloop == 0 {
        iloop = 1;
    }
    let sx = src.w as i32;
    let sy = src.h as i32;
    for y in 0..sy {
        for x in 0..sx {
            let mut fvalmax = 0.0;
            for i in 1..=iloop {
                let mut fyy = y as f64 - foffy * i as f64 / iloop as f64;
                let mut yy = fyy as i32;
                fyy -= yy as f64;
                let mut fxx = x as f64 - foffx * i as f64 / iloop as f64;
                let mut xx = fxx as i32;
                fxx -= xx as f64;
                let mut v00 = 0;
                let mut v01 = 0;
                let mut v10 = 0;
                let mut v11 = 0;
                if xx >= 0 && xx < sx && yy >= 0 && yy < sy {
                    v00 = src.get_alpha(xx as usize, yy as usize);
                }
                xx += 1;
                if xx >= 0 && xx < sx && yy >= 0 && yy < sy {
                    v01 = src.get_alpha(xx as usize, yy as usize);
                }
                xx -= 1;
                yy += 1;
                if xx >= 0 && xx < sx && yy >= 0 && yy < sy {
                    v10 = src.get_alpha(xx as usize, yy as usize);
                }
                xx += 1;
                if xx >= 0 && xx < sx && yy >= 0 && yy < sy {
                    v11 = src.get_alpha(xx as usize, yy as usize);
                }
                let fv0 = v00 as f64 + (v01 - v00) as f64 * fxx;
                let fv1 = v10 as f64 + (v11 - v10) as f64 * fxx;
                let mut fval = fv0 + (fv1 - fv0) * fyy;
                fval *= (grad * (iloop - i + 1) as f64 / iloop as f64 + (100.0 - grad)) * 0.01;
                if fval > fvalmax {
                    fvalmax = fval;
                }
            }
            if inside != 0 {
                fvalmax = 255.0 - fvalmax;
            }
            coldef.a = fvalmax as i32 * isd / 100;
            dst.set_col(x as usize, y as usize, &coldef);
        }
    }
}

/// Eff.Hilight — directional edge lighting with gaussian-blurred alpha gradient.
pub fn hilight(img: &mut Bitmap, sdir: f64, sden: f64, edir: f64, offset: f64, eden: f64) {
    let w = img.w as i32;
    let h = img.h as i32;
    if w == 0 || h == 0 {
        return;
    }
    let rlx = -(sdir * std::f64::consts::PI / 180.0).sin();
    let rly = (sdir * std::f64::consts::PI / 180.0).cos();
    let edirx = -(edir * std::f64::consts::PI / 180.0).sin();
    let ediry = (edir * std::f64::consts::PI / 180.0).cos();
    let mut temp = vec![0i32; (w * h) as usize];
    let mut temp2 = vec![0i32; (w * h) as usize];
    let sigma = offset;
    let xmax = (32.0f64.min(sigma * 3.0 + 1.0)) as i32;
    let mut table = [0f64; 64];
    for x in 0..xmax {
        table[x as usize] = (-(x * x) as f64 / (2.0 * sigma * sigma)).exp();
    }
    for y in 0..h {
        for x in 0..w {
            let ax = img.get_alpha(x as usize, y as usize);
            let ax0 = if x >= 1 { img.get_alpha((x - 1) as usize, y as usize) } else { 0 };
            let ax1 = if x < w - 1 { img.get_alpha((x + 1) as usize, y as usize) } else { 0 };
            let ay0 = if y >= 1 { img.get_alpha(x as usize, (y - 1) as usize) } else { 0 };
            let ay1 = if y < h - 1 { img.get_alpha(x as usize, (y + 1) as usize) } else { 0 };
            temp[(y * w + x) as usize] =
                (((ay1 - ay0) as f64 * ediry + (ax1 - ax0) as f64 * edirx) * ax as f64) as i32;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0i32;
            for i in -xmax..=xmax {
                let xx = x + i;
                if xx < 0 || xx >= w {
                    continue;
                }
                acc = (acc as f64 + table[i.unsigned_abs() as usize] * temp[(y * w + xx) as usize] as f64) as i32;
            }
            temp2[(y * w + x) as usize] = acc;
        }
    }
    temp.fill(0);
    for x in 0..w {
        for y in 0..h {
            let mut acc = 0i32;
            for i in -xmax..=xmax {
                let yy = y + i;
                if yy < 0 || yy >= h {
                    continue;
                }
                acc = (acc as f64 + table[i.unsigned_abs() as usize] * temp2[(yy * w + x) as usize] as f64) as i32;
            }
            temp[(y * w + x) as usize] = acc;
        }
    }
    for y in 0..h {
        let ry = (y as f64 + 0.5) * 2.0 / h as f64 - 1.0;
        for x in 0..w {
            let rx = (x as f64 + 0.5) * 2.0 / w as f64 - 1.0;
            let br = -(rlx * rx + rly * ry) * sden * 2.55;
            let mut col = Col::from_argb(img.get_pix(x as usize, y as usize));
            col.change_brightness_f(br + temp[(y * w + x) as usize] as f64 * eden);
            img.set_col(x as usize, y as usize, &col);
        }
    }
}

/// Eff.MaskWipe
#[allow(clippy::too_many_arguments)]
pub fn mask_wipe(
    typ: i32,
    x: f64,
    y: f64,
    xdest: usize,
    ydest: usize,
    mut fstart: f64,
    mut fstop: f64,
    fgrad: f64,
    grad_dir: i32,
) -> f64 {
    if fstart == fstop {
        return 0.0;
    }
    let mut dir = false;
    if fstart > fstop {
        std::mem::swap(&mut fstart, &mut fstop);
        dir = true;
    }
    let xd = xdest as f64;
    let yd = ydest as f64;
    match typ {
        0 => {
            if fstop - fstart >= 360.0 {
                return 255.0;
            }
            let xx = x - xd * 0.5;
            let yy = y - yd * 0.5;
            let c = (xx * xx + yy * yy).sqrt();
            if c == 0.0 {
                return 255.0;
            }
            let rc = 1.0 / c;
            let astart = fstart * std::f64::consts::PI / 180.0;
            let astop = fstop * std::f64::consts::PI / 180.0;
            let amin = astart.min(astop);
            let amax = astart.max(astop);
            let mut a = xx.atan2(-yy) - std::f64::consts::PI * 2.0;
            while a < amin - rc {
                a += std::f64::consts::PI * 2.0;
            }
            while a > amax + rc {
                a -= std::f64::consts::PI * 2.0;
            }
            let mut alpha = 255.0;
            if a >= amin - rc && a <= amax + rc {
                if a < amin {
                    alpha *= (a - (amin - rc)) / rc;
                }
                if a > amax {
                    alpha *= (amax + rc - a) / rc;
                }
            } else {
                return 0.0;
            }
            let rgrad = if grad_dir != 0 {
                let g1 = (a - amin + rc) / ((amax - amin + 2.0 * rc) * fgrad / 100.0);
                let g2 = (a - amax - rc) / ((amin - amax) * fgrad / 100.0);
                g1.min(g2)
            } else if !dir {
                (a - amin + rc) / ((amax - amin + 2.0 * rc) * fgrad / 100.0)
            } else {
                (a - amax - rc) / ((amin - amax) * fgrad / 100.0)
            };
            alpha * rgrad.clamp(0.0, 1.0)
        }
        1 => {
            let rstart = fstart * xd.min(yd) / 200.0;
            let rstop = fstop * xd.min(yd) / 200.0;
            let xx = x - (xdest / 2) as f64;
            let yy = y - (ydest / 2) as f64;
            let c = (xx * xx + yy * yy).sqrt();
            let mut alpha = 255.0;
            if c < rstart {
                alpha = 0.0;
            }
            if c < rstart + 1.0 {
                alpha = (c - rstart) * alpha;
            }
            if c > rstop {
                alpha = 0.0;
            }
            if c > rstop - 1.0 {
                alpha = (rstop - c) * alpha;
            }
            if fgrad == 0.0 {
                return alpha;
            }
            let rgrad = if grad_dir != 0 {
                let g1 = (c - rstart) / ((rstop - rstart) * fgrad / 100.0);
                let g2 = (c - rstop) / ((rstart - rstop) * fgrad / 100.0);
                g1.min(g2)
            } else if !dir {
                (c - rstart) / ((rstop - rstart) * fgrad / 100.0)
            } else {
                (c - rstop) / ((rstart - rstop) * fgrad / 100.0)
            };
            alpha * rgrad.clamp(0.0, 1.0)
        }
        2 => {
            let rstart = (fstart + 100.0) * xd / 200.0;
            let rstop = (fstop + 100.0) * xd / 200.0;
            let mut alpha = 255.0;
            if x < rstart - 1.0 {
                return 0.0;
            }
            if x < rstart {
                alpha *= x - (rstart - 1.0);
            }
            if x > rstop + 1.0 {
                return 0.0;
            }
            if x > rstop {
                alpha *= rstop + 1.0 - x;
            }
            if fgrad == 0.0 {
                return alpha;
            }
            let rgrad = if grad_dir != 0 {
                let g1 = (x - rstart) / ((rstop - rstart) * fgrad / 100.0);
                let g2 = (x - rstop) / ((rstart - rstop) * fgrad / 100.0);
                g1.min(g2)
            } else if !dir {
                (x - rstart) / ((rstop - rstart) * fgrad / 100.0)
            } else {
                (x - rstop) / ((rstart - rstop) * fgrad / 100.0)
            };
            alpha * rgrad.clamp(0.0, 1.0)
        }
        3 => {
            let rstop = (-fstart + 100.0) * yd / 200.0;
            let rstart = (-fstop + 100.0) * yd / 200.0;
            let mut alpha = 255.0;
            if y < rstart - 1.0 {
                return 0.0;
            }
            if y < rstart {
                alpha *= y - (rstart - 1.0);
            }
            if y > rstop + 1.0 {
                return 0.0;
            }
            if y > rstop {
                alpha *= rstop + 1.0 - y;
            }
            if fgrad == 0.0 {
                return alpha;
            }
            let rgrad = if grad_dir != 0 {
                let g1 = (y - rstart) / ((rstop - rstart) * fgrad / 100.0);
                let g2 = (y - rstop) / ((rstart - rstop) * fgrad / 100.0);
                g1.min(g2)
            } else if dir {
                (y - rstart) / ((rstop - rstart) * fgrad / 100.0)
            } else {
                (y - rstop) / ((rstart - rstop) * fgrad / 100.0)
            };
            alpha * rgrad.clamp(0.0, 1.0)
        }
        _ => 255.0,
    }
}
