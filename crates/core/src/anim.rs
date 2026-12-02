//! Animated export: APNG (chunk-level port of APng.java) and animated GIF,
//! plus per-frame file sequences (TextCounter port).

use crate::bitmap::Bitmap;

fn crc32(buf: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut c = 0xFFFFFFFFu32;
    for &b in buf {
        c = table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

fn chunk(out: &mut Vec<u8>, typ: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(typ);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Extract the first IDAT chunk (len+type+data+crc) of an encoded PNG.
fn first_idat(png: &[u8]) -> Option<(usize, usize)> {
    let mut pos = 8usize;
    while pos + 8 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        if &png[pos + 4..pos + 8] == b"IDAT" {
            return Some((pos, len + 12));
        }
        pos += len + 12;
    }
    None
}

fn frame_cell(strip: &Bitmap, frames: usize, horz: bool, j: usize) -> Bitmap {
    let (fw, fh) = if horz { (strip.w / frames, strip.h) } else { (strip.w, strip.h / frames) };
    let (dx, dy) = if horz { (fw * j, 0) } else { (0, fh * j) };
    let mut out = Bitmap::new(fw, fh);
    for y in 0..fh {
        for x in 0..fw {
            let sx = dx + x;
            let sy = dy + y;
            if sx < strip.w && sy < strip.h {
                out.set_pix(x, y, strip.get_pix(sx, sy));
            }
        }
    }
    out
}

/// APNG writer — port of JKnobMan APng.java (dispose=background, blend=source).
pub fn write_apng(
    path: &str,
    strip: &Bitmap,
    frames: usize,
    horz: bool,
    loop_: i32,
    duration: i32,
    bidir: bool,
) -> std::io::Result<()> {
    let frames = frames.max(1);
    let (w1, h1) = if horz { (strip.w / frames, strip.h) } else { (strip.w, strip.h / frames) };
    let mut num = frames;
    if bidir && num > 2 {
        num = num * 2 - 2;
    }
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w1 as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h1 as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    let mut actl = Vec::new();
    actl.extend_from_slice(&(num as u32).to_be_bytes());
    actl.extend_from_slice(&(loop_ as u32).to_be_bytes());
    chunk(&mut out, b"acTL", &actl);
    let mut seq = 0u32;
    for i in 0..num {
        // APng.java uses `i > frames` (not >=) for the bounce index
        let j = if i > frames { frames * 2 - i - 2 } else { i };
        let cell = frame_cell(strip, frames, horz, j);
        let png = crate::export::encode_png(&cell)?;
        let (p, idat_len) = first_idat(&png).expect("idat");
        let mut fctl = Vec::new();
        fctl.extend_from_slice(&seq.to_be_bytes());
        seq += 1;
        fctl.extend_from_slice(&(w1 as u32).to_be_bytes());
        fctl.extend_from_slice(&(h1 as u32).to_be_bytes());
        fctl.extend_from_slice(&0u32.to_be_bytes());
        fctl.extend_from_slice(&0u32.to_be_bytes());
        fctl.extend_from_slice(&(duration as u16).to_be_bytes());
        fctl.extend_from_slice(&1000u16.to_be_bytes());
        fctl.push(1); // dispose: background
        fctl.push(0); // blend: source
        chunk(&mut out, b"fcTL", &fctl);
        if i == 0 {
            out.extend_from_slice(&png[p..p + idat_len]);
        } else {
            let data_len = idat_len - 12;
            let mut fdat = Vec::new();
            fdat.extend_from_slice(&seq.to_be_bytes());
            seq += 1;
            fdat.extend_from_slice(&png[p + 8..p + 8 + data_len]);
            chunk(&mut out, b"fdAT", &fdat);
        }
    }
    chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out)
}

/// Animated GIF writer with transparency (index 0), neuquant palette.
pub fn write_gif(
    path: &str,
    strip: &Bitmap,
    frames: usize,
    horz: bool,
    loop_: i32,
    duration: i32,
    bidir: bool,
) -> std::io::Result<()> {
    let frames = frames.max(1);
    let (w1, h1) = if horz { (strip.w / frames, strip.h) } else { (strip.w, strip.h / frames) };
    let mut num = frames;
    if bidir && num > 2 {
        num = num * 2 - 2;
    }
    let file = std::fs::File::create(path)?;
    let io_err = |e: gif::EncodingError| std::io::Error::new(std::io::ErrorKind::Other, e.to_string());
    let mut enc = gif::Encoder::new(file, w1 as u16, h1 as u16, &[]).map_err(io_err)?;
    if loop_ == 0 {
        enc.set_repeat(gif::Repeat::Infinite).map_err(io_err)?;
    } else {
        enc.set_repeat(gif::Repeat::Finite(loop_ as u16)).map_err(io_err)?;
    }
    for i in 0..num {
        let j = if i >= frames { frames * 2 - i - 2 } else { i };
        let cell = frame_cell(strip, frames, horz, j);
        let rgba = cell.to_rgba8();
        // quantize opaque colors only; reserve palette index 0 for transparency
        let opaque: Vec<u8> = rgba
            .chunks_exact(4)
            .filter(|p| p[3] >= 128)
            .flat_map(|p| p.iter().copied())
            .collect();
        let nq = color_quant::NeuQuant::new(10, 255, &opaque);
        let mut palette = vec![0u8; 256 * 3];
        for idx in 1..256 {
            if let Some(c) = nq.lookup(idx - 1) {
                palette[idx * 3] = c[0];
                palette[idx * 3 + 1] = c[1];
                palette[idx * 3 + 2] = c[2];
            }
        }
        let mut indexed = vec![0u8; w1 * h1];
        for (p, px) in rgba.chunks_exact(4).enumerate() {
            if px[3] >= 128 {
                let idx = nq.index_of(px);
                indexed[p] = (idx + 1).min(255) as u8;
            }
        }
        let mut frame = gif::Frame::default();
        frame.width = w1 as u16;
        frame.height = h1 as u16;
        frame.delay = (duration / 10).max(1) as u16;
        frame.dispose = gif::DisposalMethod::Background;
        frame.transparent = Some(0);
        frame.palette = Some(palette);
        frame.buffer = std::borrow::Cow::Owned(indexed);
        enc.write_frame(&frame).map_err(io_err)?;
    }
    Ok(())
}

/// Port of TextCounter.java — increment trailing number in a filename.
pub struct TextCounter {
    pub str: String,
}

impl TextCounter {
    pub fn new(s: &str) -> Self {
        TextCounter { str: s.to_string() }
    }
    pub fn current(&self) -> String {
        self.str.clone()
    }
    pub fn next(&mut self) -> String {
        let (base, ext) = match self.str.rfind('.') {
            Some(p) => (self.str[..p].to_string(), self.str[p..].to_string()),
            None => (self.str.clone(), String::new()),
        };
        let b: Vec<char> = base.chars().collect();
        let mut p = b.len();
        let mut n = 0;
        while p > 0 {
            p -= 1;
            if b[p].is_ascii_digit() {
                n += 1;
            } else {
                p += 1;
                break;
            }
        }
        let num: i64 = if n > 0 { base[p..p + n].parse().unwrap_or(0) } else { 0 };
        let form = if n > 0 && b[p] == '0' {
            format!("{:0width$}", num + 1, width = n)
        } else {
            format!("{}", num + 1)
        };
        self.str = format!("{}{}{}", &base[..p], form, ext);
        self.str.clone()
    }
}

/// Export option 1: individual frame files.
pub fn write_frames(
    base_path: &str,
    strip: &Bitmap,
    frames: usize,
    horz: bool,
    format: &str,
) -> std::io::Result<()> {
    let mut tc = TextCounter::new(base_path);
    for i in 0..frames {
        let cell = frame_cell(strip, frames, horz, i);
        let path = tc.current();
        if format == "tga" {
            crate::export::write_tga(&cell, &path, 0, 0, cell.w, cell.h)?;
        } else {
            cell.write_png(&path)?;
        }
        tc.next();
    }
    Ok(())
}
