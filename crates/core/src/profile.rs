//! .knob file IO.
//! A .knob file is a PNG thumbnail whose `tEXt` chunk (keyword "Comment") holds
//! an INI profile. Plain INI files are also accepted for reading.

use crate::bitmap::Bitmap;
use crate::col::Col;
use crate::model::{Layer, Project};
use crate::params::{ParamValue, EFF_ANIM_TABLE, PRIM_TYPES};
use crate::tex::Tex;
use std::sync::Arc;

#[derive(Default)]
pub struct Section {
    pub name: String,
    pub entries: Vec<(String, String)>,
}

#[derive(Default)]
pub struct Profile {
    pub sections: Vec<Section>,
}

impl Profile {
    pub fn parse(text: &str) -> Self {
        let mut p = Profile::default();
        let mut cur = Section::default();
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if line.starts_with('[') && line.contains(']') {
                if !cur.name.is_empty() || !cur.entries.is_empty() {
                    p.sections.push(std::mem::take(&mut cur));
                }
                cur.name = line[1..line.find(']').unwrap()].to_string();
            } else if let Some(eq) = line.find('=') {
                cur.entries.push((line[..eq].to_string(), line[eq + 1..].to_string()));
            }
        }
        if !cur.name.is_empty() || !cur.entries.is_empty() {
            p.sections.push(cur);
        }
        p
    }

    fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    pub fn read_s(&self, sec: &str, key: &str, def: &str) -> String {
        self.section(sec)
            .and_then(|s| s.entries.iter().find(|(k, _)| k == key))
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| def.to_string())
    }
    pub fn read_i(&self, sec: &str, key: &str, def: i32) -> i32 {
        self.read_s(sec, key, "")
            .trim()
            .parse()
            .unwrap_or(def)
    }
    pub fn read_f(&self, sec: &str, key: &str, def: f64) -> f64 {
        self.read_s(sec, key, "")
            .replace(',', ".")
            .trim()
            .parse()
            .unwrap_or(def)
    }

    /// Extract an embedded hex-chunked file (TexBmp / ImgBmp).
    pub fn extract_file(&self, sec: &str, base: &str) -> Vec<u8> {
        let Some(s) = self.section(sec) else { return Vec::new() };
        let key0 = format!("{base}0");
        let Some(start) = s.entries.iter().position(|(k, _)| *k == key0) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (_, val) in &s.entries[start..] {
            if val.starts_with('[') {
                break;
            }
            let bytes = val.as_bytes();
            let mut j = 0;
            while j + 1 < bytes.len() {
                let hi = (bytes[j] as char).to_digit(16);
                let lo = (bytes[j + 1] as char).to_digit(16);
                if let (Some(h), Some(l)) = (hi, lo) {
                    out.push((h * 16 + l) as u8);
                }
                j += 2;
            }
            if val.len() < 512 {
                break;
            }
        }
        out
    }
}

/// Pull the INI body out of a .knob file.
/// Supported containers: PNG with tEXt "Comment" (1.3.x), legacy "KM" wrapper
/// (PNG thumbnail + INI), plain UTF-8/UTF-16 INI.
pub fn extract_ini(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        let mut pos = 8usize;
        while pos + 8 <= bytes.len() {
            let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                as usize;
            let typ = &bytes[pos + 4..pos + 8];
            let data_start = pos + 8;
            if data_start + len > bytes.len() {
                break;
            }
            if typ == b"tEXt" {
                let data = &bytes[data_start..data_start + len];
                if let Some(nul) = data.iter().position(|&b| b == 0) {
                    if &data[..nul] == b"Comment" {
                        return Some(String::from_utf8_lossy(&data[nul + 1..]).into_owned());
                    }
                }
            }
            if typ == b"IEND" {
                break;
            }
            pos = data_start + len + 4;
        }
        None
    } else if bytes.starts_with(b"KM") && bytes.len() > 6 {
        // legacy KnobMan: "KM" + LE u32 INI offset + PNG chunk stream + INI body
        let len = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
        let off = len;
        if off + 2 > bytes.len() {
            return None;
        }
        let body = &bytes[off..];
        if body[1] == 0 {
            let u16s: Vec<u16> = body
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            Some(String::from_utf16_lossy(&u16s))
        } else {
            Some(String::from_utf8_lossy(body).into_owned())
        }
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Some(String::from_utf16_lossy(&u16s))
    } else {
        Some(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// Extract the thumbnail PNG embedded in a .knob file (for parity testing).
pub fn extract_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(bytes.to_vec())
    } else if bytes.starts_with(b"KM") && bytes.len() > 6 {
        let len = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
        if 8 <= len && len <= bytes.len() {
            let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
            v.extend_from_slice(&bytes[8..len]);
            Some(v)
        } else {
            None
        }
    } else {
        None
    }
}

fn read_anim(p: &Profile, sec: &str, anim: &str, curve: &str) -> i32 {
    if p.read_i(sec, anim, 0) == 0 {
        0
    } else {
        p.read_i(sec, curve, 1) + 1
    }
}

pub fn load_project(path: &str) -> Result<Project, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let ini = extract_ini(&bytes).ok_or("no profile found in file")?;
    let p = Profile::parse(&ini);
    let mut proj = Project::default();

    let sec = "Prefs";
    proj.prefs.out_w = p.read_i(sec, "OutputSizeX", 32);
    proj.prefs.out_h = p.read_i(sec, "OutputSizeY", 32);
    proj.prefs.oversampling = p.read_i(sec, "OverSampling", 0);
    proj.prefs.alignhorz = p.read_i(sec, "AlignHorizontal", 0);
    let n = p.read_i(sec, "NumOfImage", 0);
    if n > 0 {
        proj.prefs.render_frames = n;
        proj.prefs.preview_frames = n;
    } else {
        proj.prefs.render_frames = p.read_i(sec, "RenderFrames", 31);
        proj.prefs.preview_frames = p.read_i(sec, "PreviewFrames", 5);
    }
    proj.prefs.bkcolor = Col::rgb(
        p.read_i(sec, "BkColorR", 255),
        p.read_i(sec, "BkColorG", 255),
        p.read_i(sec, "BkColorB", 255),
    );
    let nlayers = p.read_i(sec, "Layers", 1).max(0) as usize;
    proj.layers = (0..nlayers).map(|_| Layer::new()).collect();

    // animation curves
    let suffix = ["0", "1", "2", "3", "4", "a", "b", "c", "d", "e", "f", "5"];
    for i in 0..8 {
        let ii = i + 1;
        let c = &mut proj.curves[i];
        c.lv[0] = p.read_i(sec, &format!("Curve{ii}L0"), 0);
        for j in 1..11 {
            let n = suffix[j];
            c.tm[j] = p.read_i(sec, &format!("Curve{ii}T{n}"), -1);
            c.lv[j] = p.read_i(sec, &format!("Curve{ii}L{n}"), -1);
        }
        c.lv[11] = p.read_i(sec, &format!("Curve{ii}L5"), 100);
        c.tm[0] = 0;
        c.tm[11] = 100;
        c.stepreso = p.read_i(sec, &format!("Curve{ii}StepReso"), 0);
    }
    for i in 0..nlayers {
        let v = p.read_i(sec, &format!("Visible1_{i}"), -1);
        if v >= 0 {
            proj.layers[i].visible = v != 0;
        }
    }
    for i in 0..24 {
        proj.pal[i] = p.read_i("Pal", &format!("Pal{i}"), -1);
    }

    let knob_dir = std::path::Path::new(path).parent().map(|p| p.to_path_buf());

    for i in 0..nlayers {
        let sec = format!("Layer{}", i + 1);
        let (prev_layers, rest) = proj.layers.split_at_mut(i);
        let ly = &mut rest[0];
        if p.read_i(&sec, "Visible", -1) >= 0 {
            // only override if the Prefs-level value was absent
            if p.read_i("Prefs", &format!("Visible1_{i}"), -1) < 0 {
                ly.visible = p.read_i(&sec, "Visible", 1) != 0;
            }
        }
        ly.solo = p.read_i(&sec, "VisibleSolo", 0) != 0;
        ly.name = p.read_s(&sec, "Name", "");
        let prim_name = p.read_s(&sec, "Primitive", "None");
        let ty = PRIM_TYPES.iter().position(|t| *t == prim_name).unwrap_or(0) as i32;
        ly.prim.set_i("Type", ty);
        ly.prim.set(
            "Color",
            ParamValue::C(Col::rgb(
                p.read_i(&sec, "ColR", 255),
                p.read_i(&sec, "ColG", 0),
                p.read_i(&sec, "ColB", 0),
            )),
        );
        // float/int params: read with registry defaults
        for d in crate::params::PRIM_DEFS {
            if d.key == "Type" || d.key == "Color" {
                continue;
            }
            match d.kind {
                crate::params::Kind::Val => {
                    let v = p.read_f(&sec, d.key, d.def.as_f());
                    ly.prim.set_f(d.key, v);
                }
                crate::params::Kind::Int | crate::params::Kind::Check | crate::params::Kind::Sel => {
                    let v = p.read_i(&sec, d.key, d.def.as_i());
                    ly.prim.set_i(d.key, v);
                }
                crate::params::Kind::Text | crate::params::Kind::File => {
                    if d.key == "Color" || d.key == "Type" {
                        continue;
                    }
                    let def = d.def.as_s();
                    let v = p.read_s(&sec, d.key, &def);
                    ly.prim.set_s(d.key, &v);
                }
                _ => {}
            }
        }
        for d in crate::params::EFF_DEFS {
            match d.kind {
                crate::params::Kind::Val => {
                    let v = p.read_f(&sec, d.key, d.def.as_f());
                    ly.eff.set_f(d.key, v);
                }
                crate::params::Kind::Int | crate::params::Kind::Check | crate::params::Kind::Sel => {
                    let v = p.read_i(&sec, d.key, d.def.as_i());
                    ly.eff.set_i(d.key, v);
                }
                crate::params::Kind::Text => {
                    let def = d.def.as_s();
                    let v = p.read_s(&sec, d.key, &def);
                    ly.eff.set_s(d.key, &v);
                }
                crate::params::Kind::Anim => {
                    if let Some((_, _, _, fa, fc)) =
                        EFF_ANIM_TABLE.iter().find(|(rk, _, _, _, _)| *rk == d.key)
                    {
                        let v = read_anim(&p, &sec, fa, fc);
                        ly.eff.set_i(d.key, v);
                    }
                }
                _ => {}
            }
        }

        // texture: share with earlier layer, else embedded, else Texture dir lookup
        let texname = ly.prim.s("PrimTextureFile");
        if !texname.is_empty() {
            for prev in prev_layers.iter() {
                if prev.prim.s("PrimTextureFile") == texname {
                    if let Some(t) = &prev.texture {
                        ly.texture = Some(t.clone());
                    }
                    break;
                }
            }
            if ly.texture.is_none() {
                let tx = p.extract_file(&sec, "TexBmp");
                if !tx.is_empty() {
                    if let Some(bmp) = Bitmap::from_bytes(&tx) {
                        ly.texture = Some(Arc::new(Tex::new(bmp, texname.clone())));
                    }
                }
            }
            if ly.texture.is_none() {
                if let Some(dir) = &knob_dir {
                    for ext in ["png", "bmp", "jpg", "jpeg", "gif"] {
                        let f = dir.join("Texture").join(format!("{texname}.{ext}"));
                        if f.exists() {
                            if let Some(bmp) = Bitmap::load(f.to_str().unwrap()) {
                                ly.texture = Some(Arc::new(Tex::new(bmp, texname.clone())));
                            }
                            break;
                        }
                    }
                }
            }
        }

        // image: share with earlier layer, else embedded, else file on disk
        let file = ly.prim.s("PrimFile");
        if !file.is_empty() {
            for prev in prev_layers.iter() {
                if prev.prim.s("PrimFile") == file {
                    if let Some(im) = &prev.image {
                        ly.image = Some(im.clone());
                    }
                    break;
                }
            }
        }
        let im = p.extract_file(&sec, "ImgBmp");
        if !im.is_empty() {
            if let Some(bmp) = Bitmap::from_bytes(&im) {
                ly.image = Some(Arc::new(bmp));
            }
        }
        if ly.image.is_none() && !file.is_empty() {
            let path2 = if std::path::Path::new(&file).is_absolute() {
                std::path::PathBuf::from(&file)
            } else {
                knob_dir.as_ref().map(|d| d.join(&file)).unwrap_or_else(|| file.clone().into())
            };
            if let Some(bmp) = Bitmap::load(path2.to_str().unwrap_or(&file)) {
                ly.image = Some(Arc::new(bmp));
            }
        }
    }
    Ok(proj)
}

// ---------------------------------------------------------------- writing

struct IniWriter {
    out: String,
}

impl IniWriter {
    fn new() -> Self {
        IniWriter { out: String::new() }
    }
    fn section(&mut self, name: &str) {
        self.out.push_str(&format!("[{name}]\n"));
    }
    fn wi(&mut self, key: &str, v: i32) {
        self.out.push_str(&format!("{key}={v}\n"));
    }
    fn wf(&mut self, key: &str, v: f64) {
        self.out.push_str(&format!("{key}={v}\n"));
    }
    fn ws(&mut self, key: &str, v: &str) {
        self.out.push_str(&format!("{key}={v}\n"));
    }
    fn anim(&mut self, k1: &str, k2: &str, ka: &str, kc: &str, f: f64, t: f64, a: i32) {
        self.wf(k1, f);
        self.wf(k2, t);
        self.wi(ka, if a != 0 { 1 } else { 0 });
        self.wi(kc, (a - 1).max(0));
    }
    fn embed(&mut self, base: &str, bytes: &[u8]) {
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let mut i = 0;
        let mut n = 0;
        while i < hex.len() {
            let end = (i + 512).min(hex.len());
            self.ws(&format!("{base}{n}"), &hex[i..end]);
            i = end;
            n += 1;
        }
        if bytes.is_empty() {
            self.ws(&format!("{base}0"), "");
        }
    }
}

pub fn save_project(proj: &Project, path: &str, thumbnail: &Bitmap) -> Result<(), String> {
    let mut w = IniWriter::new();
    w.section("Prefs");
    w.ws("Version", "1490");
    w.wi("Layers", proj.layers.len() as i32);
    w.wi("CurrentLayer", 1);
    w.wi("Styles", 1);
    w.wi("CurrentStyle", 0);
    w.wi("OutputSizeX", proj.prefs.out_w);
    w.wi("OutputSizeX1", proj.prefs.out_w);
    w.wi("OutputSizeY", proj.prefs.out_h);
    w.wi("OutputSizeY1", proj.prefs.out_h);
    w.wi("OverSampling", proj.prefs.oversampling);
    w.wi("RenderFrames", proj.prefs.render_frames);
    w.wi("PreviewFrames", proj.prefs.preview_frames);
    w.wi("AlignHorizontal", proj.prefs.alignhorz);
    w.wi("BkColorR", proj.prefs.bkcolor.r);
    w.wi("BkColorG", proj.prefs.bkcolor.g);
    w.wi("BkColorB", proj.prefs.bkcolor.b);
    for (i, ly) in proj.layers.iter().enumerate() {
        w.wi(&format!("Visible1_{i}"), ly.visible as i32);
    }
    let suffix = ["0", "1", "2", "3", "4", "a", "b", "c", "d", "e", "f", "5"];
    for i in 0..8 {
        let ii = i + 1;
        let c = &proj.curves[i];
        w.wi(&format!("Curve{ii}L0"), c.lv[0]);
        for j in 1..11 {
            let n = suffix[j];
            w.wi(&format!("Curve{ii}T{n}"), c.tm[j]);
            w.wi(&format!("Curve{ii}L{n}"), c.lv[j]);
        }
        w.wi(&format!("Curve{ii}L5"), c.lv[11]);
        w.wi(&format!("Curve{ii}StepReso"), c.stepreso);
    }

    w.section("Pal");
    for i in 0..24 {
        if proj.pal[i] >= 0 {
            w.wi(&format!("Pal{i}"), proj.pal[i]);
        }
    }

    for (i, ly) in proj.layers.iter().enumerate() {
        w.section(&format!("Layer{}", i + 1));
        w.ws("Name", &ly.name);
        let col = ly.prim.col("Color");
        w.wi("ColR", col.r);
        w.wi("ColG", col.g);
        w.wi("ColB", col.b);
        let ty = ly.prim_type().clamp(0, 15) as usize;
        w.ws("Primitive", PRIM_TYPES[ty]);
        for d in crate::params::PRIM_DEFS {
            if d.key == "Type" || d.key == "Color" {
                continue;
            }
            match d.kind {
                crate::params::Kind::Val => w.wf(d.key, ly.prim.f(d.key)),
                crate::params::Kind::Int | crate::params::Kind::Check | crate::params::Kind::Sel => {
                    w.wi(d.key, ly.prim.i(d.key))
                }
                crate::params::Kind::Text | crate::params::Kind::File => {
                    w.ws(d.key, &ly.prim.s(d.key))
                }
                _ => {}
            }
        }
        for d in crate::params::EFF_DEFS {
            match d.kind {
                crate::params::Kind::Val => w.wf(d.key, ly.eff.f(d.key)),
                crate::params::Kind::Int | crate::params::Kind::Check | crate::params::Kind::Sel => {
                    w.wi(d.key, ly.eff.i(d.key))
                }
                crate::params::Kind::Text => w.ws(d.key, &ly.eff.s(d.key)),
                crate::params::Kind::Anim => {
                    if let Some((_, k1, k2, ka, kc)) =
                        EFF_ANIM_TABLE.iter().find(|(rk, _, _, _, _)| *rk == d.key)
                    {
                        w.anim(k1, k2, ka, kc, ly.eff.f(k1), ly.eff.f(k2), ly.eff.i(d.key));
                    }
                }
                _ => {}
            }
        }
        // embed texture if not already embedded by an earlier layer
        if ly.prim.f("PrimTexture") != 0.0 {
            let texname = ly.prim.s("PrimTextureFile");
            let shared = proj.layers[..i].iter().any(|l2| {
                l2.prim.f("PrimTexture") != 0.0 && l2.prim.s("PrimTextureFile") == texname
            });
            if !shared {
                if let Some(tex) = &ly.texture {
                    if let Ok(png) = crate::export::encode_png(&tex.bmp) {
                        w.embed("TexBmp", &png);
                    }
                }
            }
        }
        if ly.prim_type() == 1 {
            let file = ly.prim.s("PrimFile");
            let shared = proj.layers[..i]
                .iter()
                .any(|l2| l2.prim_type() == 1 && l2.prim.s("PrimFile") == file);
            if !shared {
                if let Some(img) = &ly.image {
                    if let Ok(png) = crate::export::encode_png(img) {
                        w.embed("ImgBmp", &png);
                    }
                }
            }
        }
    }
    w.out.push_str("[End]\n");

    let png = crate::export::encode_png_with_text(thumbnail, "Comment", &w.out)
        .map_err(|e| e.to_string())?;
    std::fs::write(path, png).map_err(|e| e.to_string())
}
