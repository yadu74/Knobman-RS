//! Image export: PNG (with optional tEXt), TGA. APNG/GIF planned.

use crate::bitmap::Bitmap;
use crate::col::Col;

pub fn encode_png(bmp: &Bitmap) -> std::io::Result<Vec<u8>> {
    encode_png_inner(bmp, None)
}

pub fn encode_png_with_text(bmp: &Bitmap, keyword: &str, text: &str) -> std::io::Result<Vec<u8>> {
    encode_png_inner(bmp, Some((keyword, text)))
}

fn encode_png_inner(bmp: &Bitmap, text: Option<(&str, &str)>) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, bmp.w as u32, bmp.h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        if let Some((k, t)) = text {
            enc.add_text_chunk(k.to_string(), t.to_string())?;
        }
        let mut writer = enc.write_header()?;
        writer.write_image_data(&bmp.to_rgba8())?;
    }
    Ok(out)
}

pub fn write_tga(bmp: &Bitmap, path: &str, x: usize, y: usize, w: usize, h: usize) -> std::io::Result<()> {
    let mut header = [0u8; 18];
    header[2] = 2;
    header[12] = (w & 0xFF) as u8;
    header[13] = ((w >> 8) & 0xFF) as u8;
    header[14] = (h & 0xFF) as u8;
    header[15] = ((h >> 8) & 0xFF) as u8;
    header[16] = 32;
    header[17] = 40; // top-down
    let mut data = header.to_vec();
    for yy in y..y + h {
        for xx in x..x + w {
            let c = bmp.get_pix(xx, yy);
            data.push((c & 0xFF) as u8);
            data.push(((c >> 8) & 0xFF) as u8);
            data.push(((c >> 16) & 0xFF) as u8);
            data.push(((c >> 24) & 0xFF) as u8);
        }
    }
    std::fs::write(path, data)
}

/// Fill background behind transparent pixels (DstOver with bkcolor).
pub fn apply_background(bmp: &mut Bitmap, bk: Col) {
    for p in bmp.px.iter_mut() {
        let a = ((*p >> 24) & 0xFF) as i32;
        if a < 255 {
            let r0 = ((*p >> 16) & 0xFF) as i32;
            let g0 = ((*p >> 8) & 0xFF) as i32;
            let b0 = (*p & 0xFF) as i32;
            let r = (r0 * a + bk.r * (255 - a)) / 255;
            let g = (g0 * a + bk.g * (255 - a)) / 255;
            let b = (b0 * a + bk.b * (255 - a)) / 255;
            *p = 0xFF000000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
        }
    }
}
