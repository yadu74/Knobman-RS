//! Primitive renderers — faithful port of JKnobMan `Primitive.java`.
//! All analytical primitives are per-pixel math, identical to the original.

use crate::bitmap::Bitmap;
use crate::col::Col;
use crate::model::Layer;
use crate::tex::Tex;

pub struct PrimCtx<'a> {
    pub ly: &'a Layer,
    pub w: usize,
    pub h: usize,
    pub tex: Option<&'a Tex>,
}

impl<'a> PrimCtx<'a> {
    pub fn new(ly: &'a Layer, w: usize, h: usize) -> Self {
        PrimCtx { ly, w, h, tex: ly.texture.as_deref() }
    }
    #[inline]
    fn f(&self, k: &str) -> f64 {
        self.ly.prim.f(k)
    }
    #[inline]
    fn i(&self, k: &str) -> i32 {
        self.ly.prim.i(k)
    }
    #[inline]
    fn color(&self) -> Col {
        self.ly.prim.col("Color")
    }
    /// texture sample -> (lumi, alpha)
    #[inline]
    fn tex_sample(&self, px: f64, py: f64, txd: f64) -> (i32, i32) {
        if let Some(tex) = self.tex {
            let pix = tex.get(px, py, self.f("PrimTexZoom"));
            let lumi = (((pix & 0xFF) as i32 - 128) as f64 * txd) as i32;
            let alpha = 255 - ((255 - ((pix >> 24) & 0xFF) as i32) as f64 * txd) as i32;
            (lumi, alpha)
        } else {
            (0, 255)
        }
    }

    pub fn render(&self, bmp: &mut Bitmap, frame: i32, total: i32) {
        match self.i("Type") {
            0 => self.render_none(bmp),
            1 => self.render_image(bmp, frame, total),
            2 => self.render_circle(bmp),
            3 => self.render_circle_fill(bmp, 0),
            4 => self.render_circle_fill(bmp, 1),
            5 => self.render_wave_circle(bmp),
            6 => self.render_circle_fill(bmp, 2),
            7 => self.render_rect(bmp),
            8 => self.render_rect_fill(bmp),
            9 => self.render_triangle(bmp),
            10 => self.render_line(bmp),
            11 => self.render_radiate_line(bmp),
            12 => self.render_hlines(bmp),
            13 => self.render_vlines(bmp),
            14 => self.render_text(bmp, frame, total),
            15 => self.render_shape(bmp),
            _ => self.render_none(bmp),
        }
    }

    fn render_none(&self, bmp: &mut Bitmap) {
        bmp.clear();
    }

    fn render_image(&self, bmp: &mut Bitmap, frame: i32, total: i32) {
        bmp.clear();
        let i = self.i("PrimFrames");
        let Some(img) = self.ly.image.as_deref() else { return };
        if i == 0 {
            return;
        }
        let mut ioffx = 0usize;
        let mut ioffy = 0usize;
        let mut isw = img.w;
        let mut ish = img.h;
        if total > 1 {
            let fi = (i as i64 * frame as i64 / (total as i64 - 1)).min(i as i64 - 1) as usize;
            if self.i("PrimAlign") == 1 {
                isw /= i as usize;
                ioffx = isw * fi;
            } else {
                ish /= i as usize;
                ioffy = ish * fi;
            }
        }
        if img.w == 0 || img.h == 0 {
            return;
        }
        let mut b2 = img.clone();
        let defcolor = b2.get_pix(0, 0);
        intelli_alpha(&mut b2, defcolor, self.i("IntelliAlpha"), self.i("Transparent"));
        if self.i("AutoFit") != 0 {
            b2.decimate_to(bmp, 0, 0, self.w, self.h, ioffx, ioffy, isw, ish);
        } else {
            bmp.draw_scaled(&b2, 0, 0, isw, ish, ioffx, ioffy, isw, ish);
        }
    }

    fn render_rect(&self, bmp: &mut Bitmap) {
        let rcx = self.w as f64 * 0.5;
        let rcy = self.h as f64 * 0.5;
        let mut rxro = rcx + 0.5;
        let mut ryro = rcy + 0.5;
        let aspect = self.f("PrimAspect");
        if aspect > 0.0 {
            rxro = rxro * (100.0 - aspect.min(99.0)) / 100.0;
        }
        if aspect < 0.0 {
            ryro = ryro * (100.0 + aspect.max(-99.0)) / 100.0;
        }
        let rwidth = rcx.min(rcy) * self.f("PrimWidth") / 100.0 + 1.0;
        let rwidth2 = rwidth * 0.5;
        let rd = rwidth2 * self.f("PrimDiffuse") / 100.0;
        let rxrc = rxro - rwidth2;
        let ryrc = ryro - rwidth2;
        let rxri = rxro - rwidth;
        let ryri = ryro - rwidth;
        let rroundo = self.f("PrimRound") * rcx.min(rcy) / 100.0;
        let rroundi = rroundo - rwidth;
        let rxcc = rxro - rroundo;
        let rycc = ryro - rroundo;
        let specular = self.f("PrimSpecular");
        let base = self.color();
        for y in 0..self.h {
            let ry = -((y as f64) + 0.5 - rcy);
            let rya = ry.abs();
            for x in 0..self.w {
                let rx = -((x as f64) + 0.5 - rcx);
                let rxa = rx.abs();
                let mut ralpha = 1.0;
                let mut rspec = rwidth;
                if rxa > rxro {
                    ralpha = 0.0;
                } else if rxa > rxro - 1.0 - rd {
                    ralpha = (rxro - rxa) / (1.0 + rd);
                }
                if rya > ryro {
                    ralpha = 0.0;
                } else if rya > ryro - 1.0 - rd {
                    ralpha = ralpha * (ryro - rya) / (1.0 + rd);
                }
                if rxa >= rxcc && rya >= rycc {
                    let rdx = rxa - rxcc;
                    let rdy = rya - rycc;
                    let r = (rdx * rdx + rdy * rdy).sqrt();
                    if r > rroundo {
                        ralpha = 0.0;
                    }
                    if r > rroundo - 1.0 - rd {
                        ralpha = ralpha * (rroundo - r) / (1.0 + rd);
                    }
                    if r < rroundi {
                        ralpha = 0.0;
                    }
                    if r < rroundi + 1.0 {
                        ralpha *= r - rroundi;
                    }
                } else if rxa < rxri && rya < ryri {
                    ralpha = 0.0;
                } else if rxa < rxri + 1.0 + rd && rya < ryri + 1.0 + rd {
                    ralpha *= (rya - ryri).max(rxa - rxri) / (1.0 + rd);
                }
                if rya < ryri.min(rycc) {
                    rspec = (rxa - rxrc).abs().max(0.0);
                } else if rxa < rxri.min(rxcc) {
                    rspec = (rya - ryrc).abs().max(0.0);
                } else if rxa >= rxcc && rya >= rycc {
                    let r = ((rxa - rxcc) * (rxa - rxcc) + (rya - rycc) * (rya - rycc)).sqrt();
                    rspec = (r + (rwidth2 - rroundo)).abs();
                } else {
                    rspec = if rya - ryri > rxa - rxri {
                        (rya - ryrc).abs()
                    } else {
                        (rxa - rxrc).abs()
                    };
                }
                let ispec = ((1.0 - rspec / rwidth2) * 255.0 * specular / 100.0) as i32;
                let mut col = base;
                col.a = (ralpha * 255.0) as i32;
                col.change_brightness(ispec);
                bmp.set_col(x, y, &col);
            }
        }
    }

    fn render_rect_fill(&self, bmp: &mut Bitmap) {
        let root2 = 2.0f64.sqrt();
        let rlz = (1.0f64 / 3.0).sqrt();
        let rlx = rlz;
        let rly = rlz;
        let rmin = self.w.min(self.h) as f64;
        let rround = self.f("PrimRound") * rmin / 200.0;
        let iem = self.f("PrimEmboss").abs() as i32;
        let rembossedge = (100.0 - self.f("PrimEmbossDiffuse")) / 100.0;
        let rcx = self.w as f64 * 0.5;
        let rcy = self.h as f64 * 0.5;
        let mut rwidth = rcx;
        let mut rheight = rcy;
        let aspect = self.f("PrimAspect");
        if aspect > 0.0 {
            rwidth = rwidth * (100.0 - aspect.min(99.0)) / 100.0;
        }
        if aspect < 0.0 {
            rheight = rheight * (100.0 + aspect.max(-99.0)) / 100.0;
        }
        let diffuse = self.f("PrimDiffuse");
        let rxd = rwidth * (100.0 - diffuse) / 100.0;
        let ryd = rheight * (100.0 - diffuse) / 100.0;
        let rxe = rwidth + 1.0 - rmin * iem as f64 / 200.0 * rembossedge;
        let rxem = rwidth - rmin * iem as f64 / 200.0;
        let rye = rheight + 1.0 - rmin * iem as f64 / 200.0 * rembossedge;
        let ryem = rheight - rmin * iem as f64 / 200.0;
        let emboss = self.f("PrimEmboss");
        let txd = self.f("PrimTexture") * 0.01;
        let specular = self.f("PrimSpecular");
        let base = self.color();
        for y in 0..self.h {
            let ry = -((y as f64) + 0.5 - rcy);
            let ryn = ry / rcy;
            let rya = ry.abs();
            let rpy = y as f64 - rcy + 0.5;
            for x in 0..self.w {
                let rpx = x as f64 - rcx + 0.5;
                let (lumi, mut alpha) = self.tex_sample(rpx, rpy, txd);
                let rx = -((x as f64) + 0.5 - rcx);
                let rxn = rx / rcx;
                let rxa = rx.abs();
                if rya > rheight || rxa > rwidth {
                    alpha = 0;
                }
                if rxa > rxd {
                    alpha = (alpha as f64 * (1.0 - (rxa - rxd) / (rwidth - rxd)).max(0.0)) as i32;
                }
                if rya > ryd {
                    alpha = (alpha as f64 * (1.0 - (rya - ryd) / (rheight - ryd)).max(0.0)) as i32;
                }
                if rxa > rwidth - rround && rya > rheight - rround {
                    let rxr = rxa - rwidth + rround;
                    let ryr = rya - rheight + rround;
                    let rxrm = rxr + 1.0;
                    let ryrm = ryr + 1.0;
                    let rr2 = rround * rround;
                    if rxrm * rxrm + ryrm * ryrm >= rr2 {
                        if rxr * rxr + ryr * ryr >= rr2 {
                            alpha = 0;
                        } else {
                            let b = (rxr + ryr) * 2.0;
                            let c = rxr * rxr + ryr * ryr - rr2;
                            let v = ((b * b - 8.0 * c).sqrt() - b) * 0.25;
                            alpha = (alpha as f64 * v) as i32;
                        }
                    }
                }
                let rround2 = rround * rxe.min(rye) / rwidth.min(rheight);
                let mut rxr = 0.0;
                let mut ryr = 0.0;
                let mut iembossmode = 0;
                let mut rxyr = 0.0;
                if rxa >= rxem {
                    rxr = rx / (rxa * root2);
                    ryr = 0.0;
                    iembossmode = 1;
                }
                if rya >= ryem {
                    rxr = 0.0;
                    ryr = ry / (rya * root2);
                    iembossmode = 2;
                }
                if rxa >= rxem - rround2 && rya >= ryem - rround2 {
                    rxr = if rx > 0.0 { rxa - rxem + rround2 } else { -(rxa - rxem + rround2) };
                    ryr = if ry > 0.0 { rya - ryem + rround2 } else { -(rya - ryem + rround2) };
                    rxyr = rxr * rxr + ryr * ryr;
                    if rxyr >= rround2 * rround2 {
                        let r = (2.0 * rxyr).sqrt();
                        rxr /= r;
                        ryr /= r;
                        iembossmode = 3;
                    }
                }
                let mut col = base;
                col.change_brightness_f((rxn + ryn) * 128.0 * specular / 100.0 + lumi as f64);
                if iembossmode != 0 {
                    let rtz = 1.0 / root2;
                    let r = if emboss > 0.0 {
                        rxr * rlx + ryr * rly + rtz * rlz
                    } else {
                        -rxr * rlx - ryr * rly + rtz * rlz
                    };
                    let r = r.max(0.0);
                    let mut cole = base;
                    cole.change_brightness_f(r * 255.0 - 128.0);
                    let a = match iembossmode {
                        1 => 255.0 * (rxa - rxem) / (rxe - rxem),
                        2 => 255.0 * (rya - ryem) / (rye - ryem),
                        _ => 255.0 * (rxyr.sqrt() - rround2) / (rxe - rxem),
                    };
                    let a = a.abs().clamp(0.0, 255.0);
                    col.blend_to(cole.r, cole.g, cole.b, a as i32);
                }
                col.a = alpha;
                bmp.set_col(x, y, &col);
            }
        }
    }

    fn render_wave_circle(&self, bmp: &mut Bitmap) {
        let rstep = 180.0 / self.f("PrimAngleStep");
        let rdepth = self.f("PrimWidth") * 0.01;
        let rcx = self.w as f64 * 0.5;
        let rcy = self.h as f64 * 0.5;
        let mut ray = 1.0;
        let mut rax = 1.0;
        let aspect = self.f("PrimAspect");
        if aspect > 0.0 {
            rax = (100.0 - aspect.min(99.0)) * 0.01;
        }
        if aspect < 0.0 {
            ray = (100.0 + aspect.max(-99.0)) * 0.01;
        }
        let rmax = rcx.min(rcy);
        let rd = 1.0 - self.f("PrimDiffuse") * 0.01;
        let txd = self.f("PrimTexture") * 0.01;
        let specular = self.f("PrimSpecular");
        let base = self.color();
        for y in 0..self.h {
            let rpy = y as f64 - rcy + 0.5;
            let ry = rpy / ray;
            for x in 0..self.w {
                let rpx = x as f64 - rcx + 0.5;
                let (lumi, mut alpha) = self.tex_sample(rpx, rpy, txd);
                let rx = rpx / rax;
                let rth = rx.atan2(ry).abs();
                let rcos = (rth * rstep).sin().abs();
                let rr = (rx * rx + ry * ry).sqrt();
                let rmax2 = rmax * (1.0 - rcos * rdepth);
                let mut col = base;
                col.change_brightness_f((-rx / rcx - ry / rcy) * 128.0 * specular * 0.01 + lumi as f64);
                if rr < rmax2 {
                    let rmax2m = (rmax2 - 1.0) * rd;
                    if rr >= rmax2m {
                        alpha -= ((rr - rmax2m) * 255.0 / (rmax2 - rmax2m)) as i32;
                    }
                } else {
                    alpha = 0;
                }
                col.a = alpha;
                bmp.set_col(x, y, &col);
            }
        }
    }

    fn render_circle(&self, bmp: &mut Bitmap) {
        let rcx = self.w as f64 * 0.5;
        let rcy = self.h as f64 * 0.5;
        let width = self.f("PrimWidth");
        let rminsize = rcx.min(rcy) * width * 0.01;
        let diffuse = self.f("PrimDiffuse");
        let specular = self.f("PrimSpecular");
        let mut ray = 1.0;
        let mut rax = 1.0;
        let aspect = self.f("PrimAspect");
        if aspect > 0.0 {
            rax = 100.0 / (100.0 - aspect.min(99.0));
        }
        if aspect < 0.0 {
            ray = 100.0 / (100.0 + aspect.max(-99.0));
        }
        let base = self.color();
        let mut col = Col::rgb(0, 0, 0);
        for y in 0..self.h {
            let rpy = -((y as f64) + 0.5 - rcy) * ray;
            let ry = rpy / rcy;
            let ry2 = ry * ry;
            let rym = rpy / (rcy - ray);
            let rym2 = rym * rym;
            let ryc = rpy / (rcy - rminsize * 0.5 * ray).max(0.1);
            let ryc2 = ryc * ryc;
            let ryem = rpy / (rcy - rminsize * ray + ray).max(0.1);
            let ryem2 = ryem * ryem;
            let ryd1 = rpy / (rcy - rminsize * 0.5 * diffuse / 100.0 * ray).max(0.1);
            let ryd12 = ryd1 * ryd1;
            let ryd2 = rpy / (rcy - rminsize * ray + rminsize * 0.5 * diffuse / 100.0 * ray).max(0.1);
            let ryd22 = ryd2 * ryd2;
            let rye = rpy / (rcy - rminsize * ray).max(0.1);
            let rye2 = rye * rye;
            for x in 0..self.w {
                let rpx = -((x as f64) + 0.5 - rcx) * rax;
                let rx = rpx / rcx;
                let rxm = rpx / (rcx - rax);
                let rxc = rpx / (rcx - rminsize * 0.5 * rax).max(0.1);
                let rxem = rpx / (rcx - rminsize * rax + rax).max(0.1);
                let rxe = rpx / (rcx - rminsize * rax).max(0.1);
                let rxd1 = rpx / (rcx - rminsize * 0.5 * diffuse * 0.01 * rax).max(0.1);
                let rxd2 =
                    rpx / (rcx - rminsize * rax + rminsize * 0.5 * diffuse * 0.01 * rax).max(0.1);
                let r = rx * rx + ry2;
                let rm = rxm * rxm + rym2;
                let re = rxe * rxe + rye2;
                let rem = rxem * rxem + ryem2;
                let rd1 = rxd1 * rxd1 + ryd12;
                let rd2 = rxd2 * rxd2 + ryd22;
                let _ = (rxc * rxc + ryc2, rm);
                col.r = base.r;
                col.g = base.g;
                col.b = base.b;
                let mut alpha = 255.0;
                if re < 1.0 || r > 1.0 {
                    alpha = 0.0;
                } else {
                    if re >= 1.0 && rem <= 1.0 {
                        alpha *= (1.0 - re) / (rem - re);
                    }
                    if r < 1.0 && rm >= 1.0 {
                        alpha *= (1.0 - r) / (rm - r);
                    }
                    if rd1 >= 1.0 && r < 1.0 {
                        alpha *= (1.0 - r) / (rd1 - r);
                    } else if re >= 1.0 && rd2 < 1.0 {
                        alpha *= (re - 1.0) / (re - rd2) * (re - 1.0) / (re - rd2);
                    }
                    if specular != 0.0 {
                        let v1 = 1.0 / r.sqrt();
                        let v2 = 1.0 / re.sqrt();
                        let mut v = 2.0 * (1.0 - v2) / (v1 - v2);
                        if v > 1.0 {
                            v = 2.0 - v;
                        }
                        v *= specular * 2.55;
                        col.change_brightness(v as i32);
                    }
                }
                bmp.set_pix_argb(x, y, alpha as i32, col.r, col.g, col.b);
            }
        }
    }

    fn render_circle_fill(&self, bmp: &mut Bitmap, spectype: i32) {
        let cx = self.w as f64 * 0.5;
        let cy = self.h as f64 * 0.5;
        let mut ax = cx;
        let mut ay = cy;
        let aspect = self.f("PrimAspect");
        if aspect > 0.0 {
            ax = (100.0 - aspect.min(99.0)) / 100.0 * cx;
        }
        if aspect < 0.0 {
            ay = (100.0 + aspect.max(-99.0)) / 100.0 * cy;
        }
        let emboss = self.f("PrimEmboss");
        let mut rthick = emboss.abs() / 100.0;
        if rthick == 1.0 {
            rthick = 0.99;
        }
        let rembossedge = (100.0 - self.f("PrimEmbossDiffuse")) / 100.0;
        let rd = 1.0 - self.f("PrimDiffuse") / 100.0;
        let rd2 = rd * rd;
        let rmin = ax.min(ay);
        let rlz = (1.0f64 / 3.0).sqrt();
        let rlx = rlz;
        let rly = rlz;
        let rtz = 1.0 / 2.0f64.sqrt();
        let imetalambient = (self.f("PrimAmbient") * 255.0 / 100.0) as i32;
        let mut imetalspecular = (self.f("PrimSpecular") * 255.0 / 100.0) as i32;
        let specularwidth = self.f("PrimSpecWidth");
        let dmetalspecularwidth = if specularwidth == 0.0 {
            imetalspecular = 0;
            0.0
        } else {
            (1.0 / (specularwidth * 0.01)).powi(3)
        };
        let mut rsx = -self.f("PrimLightDir");
        let mut rsy = rsx;
        let mut rsz = 50.0;
        let a = (rsx * rsx + rsy * rsy + rsz * rsz).sqrt();
        rsx /= a;
        rsy /= a;
        rsz /= a;
        let txd = self.f("PrimTexture") * 0.01;
        let specular = self.f("PrimSpecular");
        let base = self.color();
        for y in 0..self.h {
            let py = y as f64 - cy + 0.5;
            let ry = py / (ay + 0.5);
            let rym = py / (ay - 0.5);
            let rye = py / (ay + 0.5 - rmin * rthick * rembossedge);
            let ryem = py / (ay - rmin * rthick);
            for x in 0..self.w {
                let px = x as f64 - cx + 0.5;
                let rx = px / (ax + 0.5);
                let rxy = rx * rx + ry * ry;
                let rxm = px / (ax - 0.5);
                let rxym = rxm * rxm + rym * rym;
                let rxe = px / (ax + 0.5 - rmin * rthick * rembossedge);
                let rxem = px / (ax - rmin * rthick);
                let rxye = rxe * rxe + rye * rye;
                let rxyem = rxem * rxem + ryem * ryem;
                let mut col = base;
                let (lumi, mut alpha) = self.tex_sample(px, py, txd);
                if rxye < 1.0 {
                    match spectype {
                        0 => {
                            col.change_brightness_f((-rx - ry) * 128.0 * specular / 100.0 + lumi as f64);
                        }
                        1 => {
                            let th = ry.atan2(rx);
                            let d = (th * 2.0).sin();
                            let d2 = ((d + 1.0) * 0.5).powf(dmetalspecularwidth);
                            let a = (d + 1.0) * 0.5 * (255 - imetalambient) as f64
                                + imetalambient as f64
                                + d2 * imetalspecular as f64
                                + lumi as f64;
                            col.change_brightness(a as i32 - 256);
                        }
                        _ => {
                            let rz = (1.0 - rxy).sqrt();
                            let mut d = -rx * rsx - ry * rsy + rz * rsz;
                            let mut a = imetalambient as f64 + (255 - imetalambient) as f64 * d;
                            d = 2.0 * rz * d - rsz;
                            d = if d <= 0.0 {
                                0.0
                            } else {
                                (d.ln() * (110.0 - specularwidth) / 10.0).exp()
                            };
                            a += lumi as f64;
                            let mut b = imetalspecular as f64 * d;
                            if b < 0.0 {
                                b = 0.0;
                            }
                            col.bright(a as i32);
                            col.change_brightness(b as i32);
                        }
                    }
                }
                if rxyem >= 1.0 {
                    let rr2 = (2.0 * rxy).sqrt();
                    let rtx = -rx / rr2;
                    let rty = -ry / rr2;
                    let mut cole = base;
                    if emboss > 0.0 {
                        let r = rtx * rlx + rty * rly + rtz * rlz;
                        cole.change_brightness_f(r * 255.0 - 128.0);
                    } else if emboss < 0.0 {
                        let r = -rtx * rlx - rty * rly + rtz * rlz;
                        cole.change_brightness_f(r * 255.0 - 128.0);
                    }
                    let a = (255.0 * ((1.0 - rxyem) / (rxye - rxyem)).abs()).clamp(0.0, 255.0);
                    if rxye < 1.0 {
                        col.blend_to(cole.r, cole.g, cole.b, a as i32);
                    } else {
                        col.copy(&cole);
                    }
                }
                if rxy > 1.0 {
                    alpha = 0;
                }
                if rd2 < 1.0 && rxy > rd2 {
                    alpha = (alpha as f64 * (1.0 - (rxy - rd2) / (1.0 - rd2))) as i32;
                }
                if rxym >= 1.0 {
                    alpha = ((1.0 - rxy) / (rxym - rxy) * alpha as f64) as i32;
                }
                col.a = alpha;
                bmp.set_col(x, y, &col);
            }
        }
    }

    fn render_triangle(&self, bmp: &mut Bitmap) {
        let rcx = self.w as f64 * 0.5;
        let rcy = self.h as f64 * 0.5;
        let rylen = self.h as f64 * self.f("PrimLength") * 0.01;
        let rwidth = self.w as f64 * self.f("PrimWidth") * 0.005;
        let rd = 1.0 - self.f("PrimDiffuse") * 0.01;
        let txd = self.f("PrimTexture") * 0.01;
        let specular = self.f("PrimSpecular");
        let base = self.color();
        for y in 0..self.h {
            let rpy = y as f64 - rcy + 0.5;
            for x in 0..self.w {
                let rpx = x as f64 - rcx + 0.5;
                let (lumi, mut alpha) = self.tex_sample(rpx, rpy, txd);
                let mut col = base;
                if y as f64 > rylen {
                    alpha = 0;
                } else {
                    let rx = ((x as f64) + 0.5 - rcx).abs();
                    let rxline = rwidth * y as f64 / rylen + 1.0;
                    let rxline2 = (rxline - 1.0) * rd;
                    if rx >= rxline2 {
                        alpha = if rx < rxline {
                            ((1.0 - (rx - rxline2) / (rxline - rxline2)) * alpha as f64) as i32
                        } else {
                            0
                        };
                    }
                    let mut ia = if rxline == 0.0 {
                        255
                    } else {
                        ((255.0 - rx / rxline * 255.0) * specular * 0.01) as i32
                    };
                    ia += lumi;
                    ia = ia.clamp(0, 254);
                    col.change_brightness(ia);
                }
                col.a = alpha;
                bmp.set_col(x, y, &col);
            }
        }
    }

    fn render_line(&self, bmp: &mut Bitmap) {
        let colbase = self.color();
        let rwidth = self.w as f64 * self.f("PrimWidth") / 400.0;
        let mut rleny = self.h as f64 * self.f("PrimLength") / 100.0 - rwidth;
        if rleny < rwidth {
            rleny = rwidth;
        }
        let rxc = self.w as f64 * 0.5;
        let rd = 1.0 - self.f("PrimDiffuse") / 100.0;
        let rwidth2 = (rwidth - 1.0) * rd;
        let specular = self.f("PrimSpecular");
        let mut col = Col::rgb(0, 0, 0);
        for y in 0..self.h {
            let ry = y as f64 + 0.5;
            let ryp = if ry < rwidth {
                rwidth
            } else if ry < rleny {
                ry
            } else {
                rleny
            };
            let rdy = ry - ryp;
            for x in 0..self.w {
                let rx = x as f64 + 0.5;
                let rdx = rx - rxc;
                let rdistance = (rdx * rdx + rdy * rdy).sqrt();
                let alpha;
                if rdistance >= rwidth {
                    col.copy(&colbase);
                    alpha = 0;
                } else {
                    let mut ia = ((255.0 - rdistance / rwidth * 255.0) * specular / 100.0) as i32;
                    ia = ia.clamp(0, 255);
                    col.copy(&colbase);
                    col.change_brightness(ia);
                    alpha = if rdistance >= rwidth2 {
                        (255.0 - 255.0 * (rdistance - rwidth2) / (rwidth - rwidth2)) as i32
                    } else {
                        255
                    };
                }
                col.a = alpha;
                bmp.set_col(x, y, &col);
            }
        }
    }

    fn render_radiate_line(&self, bmp: &mut Bitmap) {
        let anglestep = self.f("PrimAngleStep");
        if self.w == 0 || self.h == 0 || anglestep == 0.0 {
            return;
        }
        let vcx = self.w as f64 * 0.5;
        let vcy = self.h as f64 * 0.5;
        let rwidth = vcx * self.f("PrimWidth") / 200.0 + 1.0;
        let rd = 1.0 - self.f("PrimDiffuse") / 100.0;
        let rwidth2 = (rwidth - 1.0) * rd;
        let mut rleny = self.h as f64 * self.f("PrimLength") / 200.0;
        if rleny < rwidth {
            rleny = rwidth;
        }
        let mut aspx = 1.0;
        let mut aspy = 1.0;
        let aspect = self.f("PrimAspect");
        if aspect > 0.0 {
            aspx = (100.0 - aspect.min(99.0)) / 100.0;
        }
        if aspect < 0.0 {
            aspy = (100.0 + aspect.max(-99.0)) / 100.0;
        }
        aspx *= self.w as f64 / self.h as f64;
        // base segment endpoints (relative to center), rotated per spoke
        let p1 = (0.0, -vcy + rwidth);
        let p2 = (0.0, -vcy + rleny);
        let rot = |th: f64, p: (f64, f64)| -> (f64, f64) {
            let s = (th * std::f64::consts::PI / 180.0).sin();
            let c = (th * std::f64::consts::PI / 180.0).cos();
            let x = c * p.0 + s * p.1;
            let y = c * p.1 - s * p.0;
            (x * aspx + vcx, y * aspy + vcy)
        };
        let tc1 = rot(0.0, p1);
        let tc2 = rot(0.0, p2);
        let mut segs = vec![(tc1, tc2)];
        let mut th = anglestep;
        while th <= 180.0 {
            segs.push((rot(th, p1), rot(th, p2)));
            segs.push((rot(-th, p1), rot(-th, p2)));
            th += anglestep;
        }
        let specular = self.f("PrimSpecular");
        let base = self.color();
        for y in 0..self.h {
            for x in 0..self.w {
                let px = x as f64 + 0.5;
                let py = y as f64 + 0.5;
                let mut d = f64::MAX;
                for (a, b) in &segs {
                    d = d.min(line_point(a.0, a.1, b.0, b.1, px, py));
                }
                let mut col = base;
                let alpha;
                if d < rwidth {
                    col.change_brightness_f((rwidth - d) / rwidth * 255.0 * specular / 100.0);
                    alpha = if d < rwidth2 {
                        255
                    } else {
                        (255.0 - (d - rwidth2) / (rwidth - rwidth2) * 255.0) as i32
                    };
                } else {
                    alpha = 0;
                }
                col.a = alpha;
                bmp.set_col(x, y, &col);
            }
        }
    }

    fn render_hlines(&self, bmp: &mut Bitmap) {
        let rcx = self.w as f64 * 0.5;
        let rcy = self.h as f64 * 0.5;
        let mut ray = 1.0;
        let mut rax = 1.0;
        let aspect = self.f("PrimAspect");
        if aspect > 0.0 {
            rax = 100.0 / (100.0 - aspect.min(99.0));
        }
        if aspect < 0.0 {
            ray = 100.0 / (100.0 + aspect.max(-99.0));
        }
        let rlen = rcx / rax * self.f("PrimLength") / 100.0;
        let ryarea = rcy / ray;
        let rwidth = ryarea * self.f("PrimWidth") / 200.0 + 1.0;
        let rwidth2 = (rwidth - 1.0) * (1.0 - self.f("PrimDiffuse") / 100.0);
        let step = self.f("PrimStep");
        let specular = self.f("PrimSpecular");
        let base = self.color();
        if self.w == 0 || self.h == 0 {
            return;
        }
        for y in 0..self.h {
            let ry = -((y as f64) + 0.5 - rcy);
            let rya = ry.abs();
            for x in 0..self.w {
                let rx = (x as f64) + 0.5 - rcx;
                let rxa = rx.abs();
                let mut rmin = 1.0;
                let alpha;
                if rya < ryarea {
                    rmin = 100000.0;
                    let mut yy = 0i32;
                    while yy <= 100 {
                        let r = if rxa < rlen {
                            (yy as f64 * (ryarea - rwidth) / 100.0 - rya).abs()
                        } else {
                            let yyy = yy as f64 * (ryarea - rwidth) / 100.0;
                            ((rxa - rlen) * (rxa - rlen) + (rya - yyy) * (rya - yyy)).sqrt()
                        };
                        if r < rmin {
                            rmin = r;
                        }
                        if step == 0.0 {
                            break;
                        }
                        yy += step as i32;
                    }
                    alpha = if rmin < rwidth {
                        if rmin < rwidth2 {
                            255.0
                        } else {
                            255.0 - (rmin - rwidth2) / (rwidth - rwidth2) * 255.0
                        }
                    } else {
                        0.0
                    };
                } else {
                    alpha = 0.0;
                }
                let mut col = base;
                col.change_brightness_f((1.0 - rmin / rwidth) * 255.0 * specular / 100.0);
                col.a = alpha as i32;
                bmp.set_col(x, y, &col);
            }
        }
    }

    fn render_vlines(&self, bmp: &mut Bitmap) {
        let rcx = self.w as f64 * 0.5;
        let rcy = self.h as f64 * 0.5;
        let mut ray = 1.0;
        let mut rax = 1.0;
        let aspect = self.f("PrimAspect");
        if aspect > 0.0 {
            rax = 100.0 / (100.0 - aspect.min(99.0));
        }
        if aspect < 0.0 {
            ray = 100.0 / (100.0 + aspect.max(-99.0));
        }
        let rlen = rcy / ray * self.f("PrimLength") / 100.0;
        let rxarea = rcx / rax;
        let rwidth = rxarea * self.f("PrimWidth") / 200.0 + 1.0;
        let rwidth2 = (rwidth - 1.0) * (1.0 - self.f("PrimDiffuse") / 100.0);
        let step = self.f("PrimStep");
        let specular = self.f("PrimSpecular");
        let base = self.color();
        if self.w == 0 || self.h == 0 {
            return;
        }
        for y in 0..self.h {
            let ry = -((y as f64) + 0.5 - rcy);
            let rya = ry.abs();
            for x in 0..self.w {
                let rx = (x as f64) + 0.5 - rcx;
                let rxa = rx.abs();
                let mut rmin = 1.0;
                let alpha;
                if rxa < rxarea {
                    rmin = 100000.0;
                    let mut xx = 0i32;
                    while xx <= 100 {
                        let r = if rya < rlen {
                            (xx as f64 * (rxarea - rwidth) / 100.0 - rxa).abs()
                        } else {
                            let xxx = xx as f64 * (rxarea - rwidth) / 100.0;
                            ((rya - rlen) * (rya - rlen) + (rxa - xxx) * (rxa - xxx)).sqrt()
                        };
                        if r < rmin {
                            rmin = r;
                        }
                        if step == 0.0 {
                            break;
                        }
                        xx += step as i32;
                    }
                    alpha = if rmin < rwidth {
                        if rmin < rwidth2 {
                            255.0
                        } else {
                            255.0 - (rmin - rwidth2) / (rwidth - rwidth2) * 255.0
                        }
                    } else {
                        0.0
                    };
                } else {
                    alpha = 0.0;
                }
                let mut col = base;
                col.change_brightness_f((1.0 - rmin / rwidth) * 255.0 * specular / 100.0);
                col.a = alpha as i32;
                bmp.set_col(x, y, &col);
            }
        }
    }

    fn render_text(&self, bmp: &mut Bitmap, frame: i32, total: i32) {
        bmp.clear();
        let text = self.ly.prim.s("PrimText");
        let mut dt = crate::dyntext::DynamicText::new(&text);
        let s = dt.get(frame, total);
        if s.is_empty() {
            return;
        }
        let size = (self.h as f64 * self.f("PrimSize") * 0.01) as f32;
        if size < 1.0 {
            return;
        }
        let fontname = self.ly.prim.s("PrimFont");
        let bold = self.i("PrimBold") != 0;
        let italic = self.i("PrimItalic") != 0;
        let Some(font) = crate::font::get_font(&fontname, bold, italic) else { return };
        let col = self.color();
        let (rgba, metrics) = crate::font::render_text(&font, &s, size, col);
        // metrics: (width, ascent, descent)
        let (tw, ascent, descent) = metrics;
        let tw = tw as i32;
        let ascent = ascent as i32;
        let descent = descent as i32;
        let spw = crate::font::char_width(&font, ' ', size) as i32;
        let x0 = match self.i("PrimTextAlign") {
            1 => spw / 2,
            2 => self.w as i32 - tw - spw / 2,
            _ => (self.w as i32 - tw) / 2,
        };
        let y0 = (self.h as i32 + ascent - descent) / 2;
        crate::font::blit(bmp, &rgba, tw.max(1) as usize, x0 as f32, (y0 - ascent) as f32);
    }

    fn render_shape(&self, bmp: &mut Bitmap) {
        bmp.clear();
        let shape = self.ly.prim.s("PrimShape");
        let fill = self.i("PrimFill") != 0;
        let w = self.w;
        let h = self.h;
        let sx = |x: f64| ((x - 128.0) / 256.0 * w as f64) as f32;
        let sy = |y: f64| ((y - 128.0) / 256.0 * h as f64) as f32;
        let mut pb = tiny_skia::PathBuilder::new();
        for part in shape.split('/') {
            if part.is_empty() {
                continue;
            }
            let pts: Vec<f64> = part
                .split(':')
                .flat_map(|seg| seg.split(','))
                .filter_map(|t| t.trim().parse::<f64>().ok())
                .collect();
            if pts.len() < 6 {
                continue;
            }
            let n = pts.len() / 6;
            for j in 0..n {
                let b = j * 6;
                if j == 0 {
                    pb.move_to(sx(pts[b + 2]), sy(pts[b + 3]));
                } else {
                    pb.cubic_to(
                        sx(pts[b - 2]), sy(pts[b - 1]),
                        sx(pts[b]), sy(pts[b + 1]),
                        sx(pts[b + 2]), sy(pts[b + 3]),
                    );
                }
            }
            if fill && n >= 1 {
                let b = (n - 1) * 6;
                pb.cubic_to(
                    sx(pts[b + 4]), sy(pts[b + 5]),
                    sx(pts[0]), sy(pts[1]),
                    sx(pts[2]), sy(pts[3]),
                );
                pb.close();
            }
        }
        let Some(path) = pb.finish() else { return };
        let mut pixmap = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
        let paint = |r: u8, g: u8, b: u8| {
            let mut p = tiny_skia::Paint::default();
            p.set_color_rgba8(r, g, b, 255);
            p.anti_alias = true;
            p
        };
        if fill {
            let dw = (w.min(h) as f64 * self.f("PrimDiffuse") * 0.005).floor() as i32;
            if dw != 0 {
                // Java RenderShape sets g2.setClip(path): the diffuse strokes
                // fade the edge from inside only, never leak outside the path.
                let mut clip = tiny_skia::Mask::new(w as u32, h as u32).unwrap();
                clip.fill_path(&path, tiny_skia::FillRule::Winding, true, Default::default());
                pixmap.fill_path(&path, &paint(0, 0, 255), tiny_skia::FillRule::Winding, Default::default(), None);
                let mut icolold = -1;
                for i in (1..=dw).rev() {
                    let icol = i * 255 / (dw + 1);
                    if icol == icolold {
                        continue;
                    }
                    let stroke = tiny_skia::Stroke { width: i as f32, ..Default::default() };
                    pixmap.stroke_path(&path, &paint(0, 0, icol as u8), &stroke, Default::default(), Some(&clip));
                    icolold = icol;
                }
            } else {
                pixmap.fill_path(&path, &paint(0, 0, 255), tiny_skia::FillRule::Winding, Default::default(), None);
            }
        } else {
            let stroke = tiny_skia::Stroke {
                width: (self.f("PrimWidth") * w as f64 * 0.005) as f32,
                ..Default::default()
            };
            pixmap.stroke_path(&path, &paint(0, 0, 255), &stroke, Default::default(), None);
        }
        let rcx = w as f64 * 0.5;
        let rcy = h as f64 * 0.5;
        let txd = self.f("PrimTexture") * 0.01;
        let specular = self.f("PrimSpecular");
        let base = self.color();
        let data = pixmap.data();
        for y in 0..h {
            let ry = -((y as f64) + 0.5 - rcy);
            let ryn = ry / rcy;
            let rpy = y as f64 - rcy + 0.5;
            for x in 0..w {
                let rpx = x as f64 - rcx + 0.5;
                let rxn = -(x as f64 + 0.5 - rcx) / rcx;
                let (lumi, alpha) = self.tex_sample(rpx, rpy, txd);
                let mut col = base;
                col.change_brightness_f((rxn + ryn) * 128.0 * specular * 0.01 + lumi as f64);
                // premultiplied blue channel == coverage * edge value
                let pm_blue = data[(y * w + x) * 4 + 2] as i32;
                col.a = pm_blue * alpha / 255;
                bmp.set_col(x, y, &col);
            }
        }
    }
}

fn line_point(x0: f64, y0: f64, x1: f64, y1: f64, px: f64, py: f64) -> f64 {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let a = dx * dx + dy * dy;
    if a == 0.0 {
        return ((x0 - px) * (x0 - px) + (y0 - py) * (y0 - py)).sqrt();
    }
    let b = dx * (x0 - px) + dy * (y0 - py);
    let t = (-(b / a)).clamp(0.0, 1.0);
    let x = t * dx + x0;
    let y = t * dy + y0;
    ((x - px) * (x - px) + (y - py) * (y - py)).sqrt()
}

/// Port of IntelliAlpha.java
fn intelli_alpha_pix(def: u32, target: u32, step: i32) -> u32 {
    let def = def & 0xFFFFFF;
    let target = target & 0xFFFFFF;
    if def == target {
        return def;
    }
    let rd = ((def >> 16) & 0xFF) as i32;
    let gd = ((def >> 8) & 0xFF) as i32;
    let bd = (def & 0xFF) as i32;
    let rt = ((target >> 16) & 0xFF) as i32;
    let gt = ((target >> 8) & 0xFF) as i32;
    let bt = (target & 0xFF) as i32;
    let mut pialpha = 0;
    loop {
        pialpha += step;
        let a = if pialpha >= 255 {
            pialpha = 255;
            1.0
        } else {
            pialpha as f64 / 255.0
        };
        let r = ((rt as f64 - rd as f64 * (1.0 - a)) / a) as i32;
        let g = ((gt as f64 - gd as f64 * (1.0 - a)) / a) as i32;
        let b = ((bt as f64 - bd as f64 * (1.0 - a)) / a) as i32;
        if a >= 1.0 || (r >= 0 && r <= 255 && g >= 0 && g <= 255 && b >= 0 && b <= 255) {
            return ((pialpha as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
        }
    }
}

pub fn intelli_alpha(bmp: &mut Bitmap, defcolor: u32, intellialpha: i32, transparent: i32) {
    if bmp.w == 0 || bmp.h == 0 || transparent == 0 {
        return;
    }
    if transparent == 1 {
        for p in bmp.px.iter_mut() {
            *p |= 0xFF000000;
        }
        return;
    }
    let mut step = 0;
    if intellialpha != 0 {
        step = 255 - intellialpha * 254 / 100;
        if step < 16 {
            step = 16;
        }
    }
    if step != 0 {
        for y in 0..bmp.h {
            for x in 0..bmp.w {
                let t = bmp.get_pix(x, y);
                bmp.set_pix(x, y, intelli_alpha_pix(defcolor, t, step));
            }
        }
    } else {
        for p in bmp.px.iter_mut() {
            if *p == defcolor {
                *p = 0;
            } else {
                *p |= 0xFF000000;
            }
        }
    }
}
