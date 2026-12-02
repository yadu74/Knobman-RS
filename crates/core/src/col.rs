//! Color type — faithful port of JKnobMan `Col.java` (MIT, g200kg).
//! Integer HLS space uses 0..240 units exactly like the original.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Col {
    pub a: i32,
    pub r: i32,
    pub g: i32,
    pub b: i32,
    pub h: i32,
    pub l: i32,
    pub s: i32,
}

impl Col {
    pub const fn rgb(r: i32, g: i32, b: i32) -> Self {
        Col { a: 255, r, g, b, h: 0, l: 0, s: 0 }
    }
    pub const fn rgba(r: i32, g: i32, b: i32, a: i32) -> Self {
        Col { a, r, g, b, h: 0, l: 0, s: 0 }
    }
    pub const fn from_argb(v: u32) -> Self {
        Col {
            a: ((v >> 24) & 0xFF) as i32,
            r: ((v >> 16) & 0xFF) as i32,
            g: ((v >> 8) & 0xFF) as i32,
            b: (v & 0xFF) as i32,
            h: 0,
            l: 0,
            s: 0,
        }
    }
    pub const fn to_argb(self) -> u32 {
        ((self.a as u32) << 24) | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }
    pub fn copy_rgb(&mut self, c: &Col) {
        self.r = c.r;
        self.g = c.g;
        self.b = c.b;
    }
    pub fn copy(&mut self, c: &Col) {
        self.r = c.r;
        self.g = c.g;
        self.b = c.b;
        self.a = c.a;
    }
    pub fn clear(&mut self) {
        self.a = 0;
        self.r = 0;
        self.g = 0;
        self.b = 0;
    }

    fn htorgb(n1: i32, n2: i32, mut h: i32) -> i32 {
        while h < 0 {
            h += 240;
        }
        while h > 240 {
            h -= 240;
        }
        if h < 40 {
            n1 + ((n2 - n1) * h + 20) / 40
        } else if h < 120 {
            n2
        } else if h < 160 {
            n1 + ((n2 - n1) * (160 - h) + 20) / 40
        } else {
            n1
        }
    }

    pub fn set_hls(&mut self, h: i32, mut l: i32, mut s: i32) {
        self.h = h;
        self.l = l;
        self.s = s;
        if l > 240 {
            l = 240;
        }
        if l < 0 {
            l = 0;
        }
        if s > 240 {
            s = 240;
        }
        if s <= 0 {
            self.g = l * 255 / 240;
            self.b = self.g;
            self.r = self.b;
        } else {
            let tmp2 = if l <= 120 { (l * (240 + s) + 120) / 240 } else { l + s - (l * s + 120) / 240 };
            let tmp1 = 2 * l - tmp2;
            self.r = (Self::htorgb(tmp1, tmp2, h + 80) * 255 + 120) / 240;
            self.g = (Self::htorgb(tmp1, tmp2, h) * 255 + 120) / 240;
            self.b = (Self::htorgb(tmp1, tmp2, h - 80) * 255 + 120) / 240;
        }
    }

    pub fn set_rgb(&mut self, r: i32, g: i32, b: i32) {
        let cmax = r.max(g).max(b);
        let cmin = r.min(g).min(b);
        self.r = r;
        self.g = g;
        self.b = b;
        self.l = ((cmax + cmin) * 240 + 255) / 510;
        if cmax == cmin {
            self.s = 0;
            self.h = 0;
        } else {
            self.s = if self.l < 120 {
                ((cmax - cmin) * 240 + (cmax + cmin) / 2) / (cmax + cmin)
            } else {
                ((cmax - cmin) * 240 + (510 - cmax - cmin) / 2) / (510 - cmax - cmin)
            };
            let rr = ((cmax - self.r) * 40 + (cmax - cmin) / 2) / (cmax - cmin);
            let gg = ((cmax - self.g) * 40 + (cmax - cmin) / 2) / (cmax - cmin);
            let bb = ((cmax - self.b) * 40 + (cmax - cmin) / 2) / (cmax - cmin);
            self.h = if self.r == cmax {
                bb - gg
            } else if self.g == cmax {
                80 + rr - bb
            } else {
                160 + gg - rr
            };
            if self.h < 0 {
                self.h += 240;
            }
            if self.h > 240 {
                self.h -= 240;
            }
        }
    }

    pub fn rgb_to_hls(&mut self) {
        self.set_rgb(self.r, self.g, self.b);
    }
    pub fn hls_to_rgb(&mut self) {
        self.set_hls(self.h, self.l, self.s);
    }

    pub fn change_brightness(&mut self, n: i32) {
        self.r = (self.r + n).clamp(0, 255);
        self.g = (self.g + n).clamp(0, 255);
        self.b = (self.b + n).clamp(0, 255);
    }
    pub fn change_brightness_f(&mut self, n: f64) {
        self.change_brightness(n as i32);
    }

    pub fn blend_to(&mut self, r: i32, g: i32, b: i32, a: i32) {
        self.r = (self.r * (256 - a) + r * a) / 256;
        self.g = (self.g * (256 - a) + g * a) / 256;
        self.b = (self.b * (256 - a) + b * a) / 256;
    }

    pub fn bright(&mut self, a: i32) {
        self.r = self.r * a / 255;
        self.g = self.g * a / 255;
        self.b = self.b * a / 255;
    }

    /// Alpha-weighted bilinear blend of 4 neighbors (Col.Blend4).
    pub fn blend4(&mut self, c01: &Col, c10: &Col, c11: &Col, x: f64, y: f64) {
        let x0 = 1.0 - x;
        let y0 = 1.0 - y;
        let mut xy00 = x0 * y0 * self.a as f64;
        let mut xy01 = x * y0 * c01.a as f64;
        let mut xy10 = x0 * y * c10.a as f64;
        let mut xy11 = x * y * c11.a as f64;
        let at = xy00 + xy01 + xy10 + xy11;
        if at != 0.0 {
            xy00 /= at;
            xy01 /= at;
            xy10 /= at;
            xy11 /= at;
        } else {
            xy00 = 0.0;
            xy01 = 0.0;
            xy10 = 0.0;
            xy11 = 0.0;
        }
        let rr = self.r as f64 * xy00 + c01.r as f64 * xy01 + c10.r as f64 * xy10 + c11.r as f64 * xy11;
        let gg = self.g as f64 * xy00 + c01.g as f64 * xy01 + c10.g as f64 * xy10 + c11.g as f64 * xy11;
        let bb = self.b as f64 * xy00 + c01.b as f64 * xy01 + c10.b as f64 * xy10 + c11.b as f64 * xy11;
        let aa = self.a as f64 * x0 * y0 + c01.a as f64 * x * y0 + c10.a as f64 * x0 * y + c11.a as f64 * x * y;
        self.a = aa as i32;
        self.r = rr as i32;
        self.g = gg as i32;
        self.b = bb as i32;
    }

    /// Brightness / contrast / saturation / hue conversion (Col.Conv).
    pub fn conv(&mut self, b: f64, c: f64, s: f64, h: f64) {
        let h = h * 0.6666666666666666;
        self.rgb_to_hls();
        self.l = ((self.l - 120) as f64 * (c + 100.0) / 100.0 + 120.0) as i32;
        self.l = (self.l as f64 + b * 240.0 / 100.0) as i32;
        if self.l >= 240 {
            self.l = 239;
        }
        if self.l < 0 {
            self.l = 0;
        }
        self.s = (self.s as f64 * (s + 100.0) / 100.0) as i32;
        self.h = (self.h as f64 + h) as i32;
        self.set_hls(self.h, self.l, self.s);
    }

    /// Source-over composite of `self` onto pixel (x,y) of `img` (Col.AddPix).
    pub fn add_pix(&self, img: &mut crate::bitmap::Bitmap, x: usize, y: usize) {
        let vald = img.get_pix(x, y);
        let a0 = ((vald >> 24) & 0xFF) as i32;
        if self.a >= 255 || a0 == 0 {
            img.set_pix(x, y, self.to_argb());
        } else {
            let r0 = ((vald >> 16) & 0xFF) as i32;
            let g0 = ((vald >> 8) & 0xFF) as i32;
            let b0 = (vald & 0xFF) as i32;
            let a = 255 - (255 - a0) * (255 - self.a) / 255;
            let aa = a0 * (255 - self.a) + self.a * 255;
            let r = (r0 * a0 * (255 - self.a) + self.r * self.a * 255) / aa;
            let g = (g0 * a0 * (255 - self.a) + self.g * self.a * 255) / aa;
            let b = (b0 * a0 * (255 - self.a) + self.b * self.a * 255) / aa;
            img.set_pix_argb(x, y, a, r, g, b);
        }
    }

    /// Col.MulAddPix — modulate alpha by mask then source-over.
    pub fn mul_add_pix(
        &mut self,
        img: &mut crate::bitmap::Bitmap,
        mask: &crate::bitmap::Bitmap,
        dx: usize,
        dy: usize,
        mx: usize,
        my: usize,
    ) {
        let valm = mask.get_pix(mx, my);
        self.a = self.a * (((valm >> 24) & 0xFF) as i32) / 255;
        self.add_pix(img, dx, dy);
    }

    pub fn hex_string(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}
