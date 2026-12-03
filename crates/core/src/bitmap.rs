//! RGBA bitmap — port of JKnobMan `Bitmap.java`.
//! Pixels stored as packed ARGB u32 (same layout as Java BufferedImage INT_RGB).

use crate::col::Col;

#[derive(Clone)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

impl Bitmap {
    pub fn new(w: usize, h: usize) -> Self {
        Bitmap { w, h, px: vec![0; w * h] }
    }

    pub fn from_rgba8(w: usize, h: usize, data: &[u8]) -> Self {
        let mut px = Vec::with_capacity(w * h);
        for p in data.chunks_exact(4) {
            px.push(((p[3] as u32) << 24) | ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32);
        }
        Bitmap { w, h, px }
    }

    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * 4);
        for &p in &self.px {
            out.push(((p >> 16) & 0xFF) as u8);
            out.push(((p >> 8) & 0xFF) as u8);
            out.push((p & 0xFF) as u8);
            out.push(((p >> 24) & 0xFF) as u8);
        }
        out
    }

    /// Load any supported image file (png/bmp/jpg/gif...).
    pub fn load(path: &str) -> Option<Self> {
        let img = image::open(path).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Some(Self::from_rgba8(w as usize, h as usize, img.as_raw()))
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Some(Self::from_rgba8(w as usize, h as usize, img.as_raw()))
    }

    #[inline]
    pub fn get_pix(&self, x: usize, y: usize) -> u32 {
        self.px[y * self.w + x]
    }
    #[inline]
    pub fn set_pix(&mut self, x: usize, y: usize, v: u32) {
        self.px[y * self.w + x] = v;
    }
    #[inline]
    pub fn set_pix_argb(&mut self, x: usize, y: usize, a: i32, r: i32, g: i32, b: i32) {
        self.px[y * self.w + x] =
            ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
    }
    #[inline]
    pub fn set_col(&mut self, x: usize, y: usize, c: &Col) {
        self.set_pix(x, y, c.to_argb());
    }
    #[inline]
    pub fn get_alpha(&self, x: usize, y: usize) -> i32 {
        ((self.px[y * self.w + x] >> 24) & 0xFF) as i32
    }
    #[inline]
    pub fn set_alpha(&mut self, x: usize, y: usize, a: i32) {
        let p = self.px[y * self.w + x];
        self.px[y * self.w + x] = (p & 0xFFFFFF) | ((a as u32) << 24);
    }

    pub fn clear(&mut self) {
        self.px.fill(0);
    }
    pub fn clear_col(&mut self, c: Col) {
        self.px.fill(c.to_argb());
    }
    pub fn clear_rect(&mut self, x: usize, y: usize, w: usize, h: usize, v: u32) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                self.px[yy * self.w + xx] = v;
            }
        }
    }

    /// Src copy (same size).
    pub fn copy_from(&mut self, src: &Bitmap) {
        self.px.copy_from_slice(&src.px);
    }

    /// Nearest-neighbor scaled blit of a source rect (Java default drawImage interp).
    pub fn draw_scaled(
        &mut self,
        src: &Bitmap,
        dx: usize,
        dy: usize,
        dw: usize,
        dh: usize,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
    ) {
        if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
            return;
        }
        for y in 0..dh {
            let syy = sy + y * sh / dh;
            if syy >= src.h {
                continue;
            }
            for x in 0..dw {
                let sxx = sx + x * sw / dw;
                if sxx >= src.w {
                    continue;
                }
                let dxx = dx + x;
                let dyy = dy + y;
                if dxx < self.w && dyy < self.h {
                    self.px[dyy * self.w + dxx] = src.px[syy * src.w + sxx];
                }
            }
        }
    }

    /// Box-average downscale / replication upscale, matching Java
    /// getScaledInstance(SCALE_AREA_AVERAGING) on non-premultiplied ARGB.
    /// When a destination pixel maps to an empty source range (upscaling),
    /// the single source pixel is replicated instead of averaging nothing.
    pub fn decimate_to(
        &self,
        dest: &mut Bitmap,
        dx: usize,
        dy: usize,
        dw: usize,
        dh: usize,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
    ) {
        if dw == 0 || dh == 0 || sw == 0 || sh == 0 {
            return;
        }
        let mut lssy = sy;
        for y in 0..dh {
            let ssy = sy + sh * (y + 1) / dh;
            let (ry0, ry1) = if ssy > lssy { (lssy, ssy) } else { (lssy, lssy + 1) };
            let mut lssx = sx;
            for x in 0..dw {
                let ssx = sx + sw * (x + 1) / dw;
                let (rx0, rx1) = if ssx > lssx { (lssx, ssx) } else { (lssx, lssx + 1) };
                let (mut aa, mut rr, mut gg, mut bb, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
                for yy in ry0..ry1.min(self.h) {
                    for xx in rx0..rx1.min(self.w) {
                        let c = self.get_pix(xx, yy);
                        aa += ((c >> 24) & 0xFF) as u64;
                        rr += ((c >> 16) & 0xFF) as u64;
                        gg += ((c >> 8) & 0xFF) as u64;
                        bb += (c & 0xFF) as u64;
                        n += 1;
                    }
                }
                if n != 0 {
                    dest.set_pix_argb(
                        dx + x,
                        dy + y,
                        (aa / n) as i32,
                        (rr / n) as i32,
                        (gg / n) as i32,
                        (bb / n) as i32,
                    );
                } else {
                    dest.set_pix(dx + x, dy + y, 0);
                }
                lssx = ssx;
            }
            lssy = ssy;
        }
    }

    /// Alpha-weighted box downscale (Bitmap.Decimation2).
    pub fn decimate_aw_to(
        &self,
        dest: &mut Bitmap,
        dx: usize,
        dy: usize,
        dw: usize,
        dh: usize,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
    ) {
        if dw == 0 || dh == 0 {
            return;
        }
        let mut lssy = sy;
        for y in 0..dh {
            let ssy = sy + sh * (y + 1) / dh;
            let (ry0, ry1) = if ssy > lssy { (lssy, ssy) } else { (lssy, lssy + 1) };
            let mut lssx = sx;
            for x in 0..dw {
                let ssx = sx + sw * (x + 1) / dw;
                let (rx0, rx1) = if ssx > lssx { (lssx, ssx) } else { (lssx, lssx + 1) };
                let (mut aa, mut rr, mut gg, mut bb, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
                for yy in ry0..ry1.min(self.h) {
                    for xx in rx0..rx1.min(self.w) {
                        let c = self.get_pix(xx, yy);
                        let a = ((c >> 24) & 0xFF) as u64;
                        aa += a;
                        rr += ((c >> 16) & 0xFF) as u64 * a;
                        gg += ((c >> 8) & 0xFF) as u64 * a;
                        bb += (c & 0xFF) as u64 * a;
                        n += 1;
                    }
                }
                if n != 0 && aa != 0 {
                    dest.set_pix_argb(
                        dx + x,
                        dy + y,
                        (aa / n) as i32,
                        (rr / aa) as i32,
                        (gg / aa) as i32,
                        (bb / aa) as i32,
                    );
                } else {
                    dest.set_pix(dx + x, dy + y, 0);
                }
                lssx = ssx;
            }
            lssy = ssy;
        }
    }

    pub fn write_png(&self, path: &str) -> std::io::Result<()> {
        let bytes = crate::export::encode_png(self)?;
        std::fs::write(path, bytes)
    }
}
