//! Text rasterization via fontdue + system font lookup (fontdb).

use crate::bitmap::Bitmap;
use crate::col::Col;
use std::sync::OnceLock;

fn db() -> &'static fontdb::Database {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

/// Resolve a family name the way OpenJDK/fontconfig does on Linux, so glyph
/// shapes match the original tool on the same machine.
fn resolve_family(name: &str) -> String {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let lower = name.to_lowercase();
    // OpenJDK logical-font aliases (Arial etc. map to the sans physical font)
    let generic = match lower.as_str() {
        "" | "sansserif" | "sans-serif" | "arial" | "helvetica" | "dialog" | "dialoginput" => "sans-serif",
        "serif" | "times" | "times new roman" | "timesnewroman" => "serif",
        "monospaced" | "courier" | "courier new" | "monospace" => "monospace",
        _ => "",
    };
    let key = if generic.is_empty() { name.to_string() } else { generic.to_string() };
    if let Some(v) = cache.lock().unwrap().get(&key) {
        return v.clone();
    }
    let resolved = if generic.is_empty() {
        // physical family name: use if installed, else fall back to sans
        if db().faces().any(|f| f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))) {
            name.to_string()
        } else {
            generic_family("sans-serif")
        }
    } else {
        generic_family(&key)
    };
    cache.lock().unwrap().insert(key, resolved.clone());
    resolved
}

/// Resolve a generic family to a physical one the way the platform's Java
/// does: fontconfig on Linux, the standard Windows families on Windows
/// (OpenJDK maps SansSerif->Arial, Serif->Times New Roman, Monospaced->Courier New).
#[cfg(unix)]
fn generic_family(key: &str) -> String {
    std::process::Command::new("fc-match")
        .arg("-f")
        .arg("%{family}")
        .arg(key)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.split(',').next().unwrap_or("").trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "sans-serif".to_string())
}

#[cfg(windows)]
fn generic_family(key: &str) -> String {
    let name = match key {
        "serif" => "Times New Roman",
        "monospace" => "Courier New",
        _ => "Arial",
    };
    if db().faces().any(|f| f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))) {
        name.to_string()
    } else {
        "sans-serif".to_string()
    }
}

#[cfg(not(any(unix, windows)))]
fn generic_family(_key: &str) -> String {
    "sans-serif".to_string()
}

pub struct Font {
    pub font: fontdue::Font,
}

pub fn get_font(name: &str, bold: bool, italic: bool) -> Option<Font> {
    let db = db();
    let resolved = resolve_family(name);
    let families: Vec<fontdb::Family> = vec![
        fontdb::Family::Name(&resolved),
        fontdb::Family::Name(name),
        fontdb::Family::SansSerif,
    ];
    let query = fontdb::Query {
        families: &families,
        weight: if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL },
        style: if italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
        ..Default::default()
    };
    let id = db.query(&query)?;
    let data = db.with_face_data(id, |data, _| data.to_vec())?;
    let font = fontdue::Font::from_bytes(data, fontdue::FontSettings::default()).ok()?;
    Some(Font { font })
}

pub fn char_width(font: &Font, c: char, size: f32) -> f32 {
    let (m, _) = font.font.rasterize(c, size);
    // Java FontMetrics without fractional metrics truncates advances
    m.advance_width.floor()
}

/// Rasterize a string; returns (rgba buffer, (width, ascent, descent)).
/// Metrics mimic Java FontMetrics: ceil'd ascent/descent, truncated advances.
pub fn render_text(font: &Font, s: &str, size: f32, col: Col) -> (Vec<u8>, (f32, f32, f32)) {
    let lm = font.font.horizontal_line_metrics(size).unwrap_or(fontdue::LineMetrics {
        ascent: size * 0.8,
        descent: -size * 0.2,
        line_gap: 0.0,
        new_line_size: size,
    });
    let mut width = 0f32;
    let mut glyphs = Vec::new();
    for c in s.chars() {
        let (m, bitmap) = font.font.rasterize(c, size);
        let adv = m.advance_width.floor();
        glyphs.push((m, bitmap, width));
        width += adv;
    }
    let ascent = lm.ascent.ceil();
    let descent = (-lm.descent).ceil();
    let hgt = (ascent + descent).ceil().max(1.0) as usize;
    let wid = width.ceil().max(1.0) as usize;
    let mut buf = vec![0u8; wid * hgt * 4];
    for (m, bitmap, adv) in glyphs {
        let gx = adv as i32 + m.xmin;
        let gy = (ascent as i32) - m.ymin - m.height as i32;
        for yy in 0..m.height {
            for xx in 0..m.width {
                let cov = bitmap[yy * m.width + xx];
                if cov == 0 {
                    continue;
                }
                let dx = gx + xx as i32;
                let dy = gy + yy as i32;
                if dx < 0 || dy < 0 || dx >= wid as i32 || dy >= hgt as i32 {
                    continue;
                }
                let idx = (dy as usize * wid + dx as usize) * 4;
                buf[idx] = col.r as u8;
                buf[idx + 1] = col.g as u8;
                buf[idx + 2] = col.b as u8;
                buf[idx + 3] = cov;
            }
        }
    }
    (buf, (width, ascent, descent))
}

/// Blit an RGBA text buffer onto bmp with top-left at (x0, baseline_y - ascent handled by caller).
/// `y0` is the baseline position.
pub fn blit(bmp: &mut Bitmap, rgba: &[u8], w: usize, x0: f32, y0: f32) {
    let h = rgba.len() / (w * 4);
    // buffer top corresponds to baseline - ascent; caller passes baseline y0,
    // and render_text built buffer with ascent offset, so top = y0 - ascent.
    // We recover ascent from metrics via caller: instead blit with top = y0 - ascent
    // passed implicitly: here y0 is top already adjusted by caller.
    let x0 = x0.round() as i32;
    let y0 = y0.round() as i32;
    for yy in 0..h {
        for xx in 0..w {
            let idx = (yy * w + xx) * 4;
            let a = rgba[idx + 3] as i32;
            if a == 0 {
                continue;
            }
            let dx = x0 + xx as i32;
            let dy = y0 + yy as i32;
            if dx < 0 || dy < 0 || dx >= bmp.w as i32 || dy >= bmp.h as i32 {
                continue;
            }
            let c = Col::rgba(rgba[idx] as i32, rgba[idx + 1] as i32, rgba[idx + 2] as i32, a);
            c.add_pix(bmp, dx as usize, dy as usize);
        }
    }
}
