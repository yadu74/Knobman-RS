//! Tiled texture sampler — port of JKnobMan `Tex.java`.
//! Both zoom levels are precomputed so sampling is immutable and thread-safe.

use crate::bitmap::Bitmap;

pub struct Tex {
    pub name: String,
    pub bmp: Bitmap,
    width: usize,
    height: usize,
    // level r=1 and r=2: (luminance, alpha) tables with wrap border
    pdata: [Vec<u8>; 2],
    adata: [Vec<u8>; 2],
    zsize: [(usize, usize); 2],
}

impl Tex {
    pub fn new(bmp: Bitmap, name: String) -> Self {
        let width = bmp.w;
        let height = bmp.h;
        let mut pdata = [Vec::new(), Vec::new()];
        let mut adata = [Vec::new(), Vec::new()];
        // base table with 1px wrap border on each side
        let bw = width + 2;
        let bh = height + 2;
        let mut base_p = vec![0u8; bw * bh];
        let mut base_a = vec![0u8; bw * bh];
        if width > 0 && height > 0 {
            for yy in 0..bh {
                for xx in 0..bw {
                    let c = bmp.get_pix(xx % width, yy % height);
                    let l = (((c >> 16) & 0xFF) * 3 + ((c >> 8) & 0xFF) * 6 + (c & 0xFF)) / 10;
                    base_p[yy * bw + xx] = l.min(255) as u8;
                    base_a[yy * bw + xx] = ((c >> 24) & 0xFF) as u8;
                }
            }
        }
        let mut zsize = [(0usize, 0usize); 2];
        for ri in 0..2 {
            let r = ri + 1;
            let zw = width / r;
            let zh = height / r;
            zsize[ri] = (zw, zh);
            let mut zp = vec![0u8; (zw + 1) * (zh + 1)];
            let mut za = vec![0u8; (zw + 1) * (zh + 1)];
            for yy in 0..zh + 1 {
                for xx in 0..zw + 1 {
                    let ind2 = yy * r * bw + xx * r;
                    if r == 1 {
                        zp[yy * (zw + 1) + xx] = base_p[ind2];
                        za[yy * (zw + 1) + xx] = base_a[ind2];
                    } else {
                        zp[yy * (zw + 1) + xx] = ((base_p[ind2] as u32
                            + base_p[ind2 + 1] as u32
                            + base_p[ind2 + bw] as u32
                            + base_p[ind2 + bw + 1] as u32)
                            / 4) as u8;
                        za[yy * (zw + 1) + xx] = ((base_a[ind2] as u32
                            + base_a[ind2 + 1] as u32
                            + base_a[ind2 + bw] as u32
                            + base_a[ind2 + bw + 1] as u32)
                            / 4) as u8;
                    }
                }
            }
            pdata[ri] = zp;
            adata[ri] = za;
        }
        Tex { name, bmp, width, height, pdata, adata, zsize }
    }

    /// Returns packed (alpha<<24 | luminance) like the original.
    pub fn get(&self, x: f64, y: f64, z: f64) -> u32 {
        if z == 0.0 || self.width == 0 {
            return 0xFF0000FF; // -16776961
        }
        let ri = if z <= 50.0 { 1 } else { 0 };
        let r = (ri + 1) as f64;
        let (zw, zh) = self.zsize[ri];
        if zw == 0 || zh == 0 {
            return 0xFF0000FF;
        }
        let z = z * r;
        let mut x = (x + 0.5) * 100.0 / z + zw as f64 * 0.5;
        let mut y = (y + 0.5) * 100.0 / z + zh as f64 * 0.5;
        x -= (x / zw as f64).floor() * zw as f64;
        y -= (y / zh as f64).floor() * zh as f64;
        let ix = x as usize;
        let iy = y as usize;
        let fx = x - ix as f64;
        let fy = y - iy as f64;
        let zp = &self.pdata[ri];
        let za = &self.adata[ri];
        let stride = zw + 1;
        let p0 = zp[iy * stride + ix] as f64 * (1.0 - fx) + zp[iy * stride + ix + 1] as f64 * fx;
        let p1 =
            zp[(iy + 1) * stride + ix] as f64 * (1.0 - fx) + zp[(iy + 1) * stride + ix + 1] as f64 * fx;
        let a0 = za[iy * stride + ix] as f64 * (1.0 - fx) + za[iy * stride + ix + 1] as f64 * fx;
        let a1 =
            za[(iy + 1) * stride + ix] as f64 * (1.0 - fx) + za[(iy + 1) * stride + ix + 1] as f64 * fx;
        let pp = (p0 * (1.0 - fy) + p1 * fy) as u32;
        let aa = (a0 * (1.0 - fy) + a1 * fy) as u32;
        (aa << 24) + pp
    }
}
