//! Shape vertex model — compatible with JKnobMan ShapeEditor string format.
//! Each vertex = [in_handle_x, in_handle_y, x, y, out_handle_x, out_handle_y]
//! in a 0..256 coordinate space (center 128).

pub type Vertex = [f64; 6];
pub type Parts = Vec<Vec<Vertex>>;

pub fn parse_shape(s: &str) -> Parts {
    let mut parts = Parts::new();
    for part in s.split('/') {
        if part.trim().is_empty() {
            continue;
        }
        let nums: Vec<f64> = part
            .split(':')
            .flat_map(|seg| seg.split(','))
            .filter_map(|t| t.trim().parse::<f64>().ok())
            .collect();
        let verts: Vec<Vertex> = nums
            .chunks_exact(6)
            .map(|c| [c[0], c[1], c[2], c[3], c[4], c[5]])
            .collect();
        if !verts.is_empty() {
            parts.push(verts);
        }
    }
    parts
}

pub fn format_shape(parts: &Parts) -> String {
    let mut out = String::new();
    for part in parts {
        out.push('/');
        for (j, v) in part.iter().enumerate() {
            if j > 0 {
                out.push(':');
            }
            for (k, val) in v.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                out.push_str(&format!("{val}"));
            }
        }
    }
    out
}

/// Sample the bezier outline of one part into polyline points (screen-space agnostic).
pub fn outline(part: &[Vertex], close: bool, steps: usize) -> Vec<(f64, f64)> {
    let mut pts = Vec::new();
    if part.is_empty() {
        return pts;
    }
    let n = part.len();
    let segs = if close { n } else { n.saturating_sub(1) };
    for j in 0..segs {
        let a = &part[j];
        let b = &part[(j + 1) % n];
        let p0 = (a[2], a[3]);
        let p1 = (a[4], a[5]);
        let p2 = (b[0], b[1]);
        let p3 = (b[2], b[3]);
        for s in 0..steps {
            let t = s as f64 / steps as f64;
            let u = 1.0 - t;
            let x = u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0;
            let y = u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1;
            pts.push((x, y));
        }
    }
    if !close {
        pts.push((part[n - 1][2], part[n - 1][3]));
    }
    pts
}

/// Export as SVG path (viewBox 0 0 256 256).
pub fn svg_export(parts: &Parts, fill: bool) -> String {
    let mut d = String::new();
    for part in parts {
        if part.is_empty() {
            continue;
        }
        d.push_str(&format!("M {} {} ", part[0][2], part[0][3]));
        let n = part.len();
        let segs = if fill { n } else { n.saturating_sub(1) };
        for j in 0..segs {
            let a = &part[j];
            let b = &part[(j + 1) % n];
            d.push_str(&format!("C {} {} {} {} {} {} ", a[4], a[5], b[0], b[1], b[2], b[3]));
        }
        if fill {
            d.push_str("Z ");
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 256 256\"><path d=\"{}\" fill=\"{}\" stroke=\"black\"/></svg>\n",
        d.trim(),
        if fill { "black" } else { "none" }
    )
}

/// Import an SVG path `d` string (M/L/C/Z, absolute) normalized into 0..256.
pub fn svg_import(d: &str) -> Parts {
    let toks: Vec<&str> = d
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    let mut parts: Parts = Vec::new();
    let mut cur: Vec<Vertex> = Vec::new();
    let mut raw: Vec<(f64, f64)> = Vec::new(); // all points for bbox
    let mut i = 0;
    let mut cmd = ' ';
    let mut start = (0.0, 0.0);
    let mut prev_out = (0.0, 0.0);
    while i < toks.len() {
        let t = toks[i];
        if t.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) {
            cmd = t.chars().next().unwrap();
            i += 1;
            if cmd == 'Z' || cmd == 'z' {
                if !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
                continue;
            }
        }
        let num = |k: usize| -> f64 { toks.get(i + k).and_then(|s| s.parse().ok()).unwrap_or(0.0) };
        match cmd {
            'M' | 'm' => {
                let (x, y) = (num(0), num(1));
                i += 2;
                if !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
                start = (x, y);
                prev_out = (x, y);
                cur.push([x, y, x, y, x, y]);
                raw.push((x, y));
                cmd = if cmd == 'M' { 'L' } else { 'l' };
            }
            'L' | 'l' => {
                let (x, y) = (num(0), num(1));
                i += 2;
                let (x, y) = if cmd == 'l' { (prev_out.0 + x, prev_out.1 + y) } else { (x, y) };
                if let Some(last) = cur.last_mut() {
                    last[4] = x;
                    last[5] = y;
                }
                cur.push([x, y, x, y, x, y]);
                raw.push((x, y));
                prev_out = (x, y);
            }
            'C' | 'c' => {
                let (x1, y1, x2, y2, x, y) = (num(0), num(1), num(2), num(3), num(4), num(5));
                i += 6;
                let (x1, y1) = if cmd == 'c' { (prev_out.0 + x1, prev_out.1 + y1) } else { (x1, y1) };
                let (x2, y2) = if cmd == 'c' { (prev_out.0 + x2, prev_out.1 + y2) } else { (x2, y2) };
                let (x, y) = if cmd == 'c' { (prev_out.0 + x, prev_out.1 + y) } else { (x, y) };
                if let Some(last) = cur.last_mut() {
                    last[4] = x1;
                    last[5] = y1;
                }
                cur.push([x2, y2, x, y, x, y]);
                raw.push((x, y));
                raw.push((x1, y1));
                raw.push((x2, y2));
                prev_out = (x, y);
            }
            _ => {
                i += 1;
            }
        }
        let _ = start;
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    // normalize bbox into [16,240]
    if !raw.is_empty() {
        let minx = raw.iter().map(|p| p.0).fold(f64::MAX, f64::min);
        let maxx = raw.iter().map(|p| p.0).fold(f64::MIN, f64::max);
        let miny = raw.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        let maxy = raw.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let span = (maxx - minx).max(maxy - miny).max(1e-6);
        let scale = 224.0 / span;
        let ox = 128.0 - (minx + maxx) * 0.5 * scale;
        let oy = 128.0 - (miny + maxy) * 0.5 * scale;
        for part in parts.iter_mut() {
            for v in part.iter_mut() {
                for k in 0..6 {
                    v[k] = if k % 2 == 0 { v[k] * scale + ox } else { v[k] * scale + oy };
                }
            }
        }
    }
    parts
}
