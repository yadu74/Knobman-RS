//! Config persistence, language files and shortcut files
//! (compatible with JKnobMan's Resource/Lang and Resource/Shortcuts INI formats).

use std::collections::HashMap;
use std::path::PathBuf;

pub fn config_path() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var("APPDATA")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".into());
        PathBuf::from(base).join("knobman-rs").join("knobman-rs.ini")
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".config").join("knobman-rs.ini")
    }
}

pub fn resource_dir() -> PathBuf {
    let exe = std::env::current_exe().ok();
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(e) = &exe {
        if let Some(d) = e.parent() {
            cands.push(d.join("resources"));
            cands.push(d.join("../resources"));
        }
    }
    cands.push(PathBuf::from("resources"));
    for c in cands {
        if c.join("Lang").exists() {
            return c;
        }
    }
    PathBuf::from("resources")
}

#[derive(Clone, Debug)]
pub struct Config {
    pub recent: Vec<String>,
    pub lang: String,
    pub shortcuts: String,
    pub zoom: f32,
    pub show_strip: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            recent: Vec::new(),
            lang: "en".into(),
            shortcuts: "default".into(),
            zoom: 2.0,
            show_strip: true,
        }
    }
}

fn parse_ini_sections(txt: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut out: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut cur = String::new();
    let mut entries: Vec<(String, String)> = Vec::new();
    for line in txt.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.contains(']') {
            if !cur.is_empty() || !entries.is_empty() {
                out.push((cur.clone(), std::mem::take(&mut entries)));
            }
            cur = line[1..line.find(']').unwrap()].to_string();
        } else if let Some(eq) = line.find('=') {
            entries.push((line[..eq].trim().to_string(), line[eq + 1..].trim().to_string()));
        }
    }
    if !cur.is_empty() || !entries.is_empty() {
        out.push((cur, entries));
    }
    out
}

pub fn load_config() -> Config {
    let mut cfg = Config::default();
    if let Ok(txt) = std::fs::read_to_string(config_path()) {
        for (sec, entries) in parse_ini_sections(&txt) {
            for (k, v) in entries {
                match (sec.as_str(), k.as_str()) {
                    ("UI", "lang") => cfg.lang = v,
                    ("UI", "shortcuts") => cfg.shortcuts = v,
                    ("UI", "zoom") => cfg.zoom = v.parse().unwrap_or(2.0),
                    ("UI", "strip") => cfg.show_strip = v != "0",
                    ("Files", _) => {
                        if let Ok(n) = k.parse::<usize>() {
                            if n >= 1 && n <= 8 && !v.is_empty() {
                                while cfg.recent.len() < n {
                                    cfg.recent.push(String::new());
                                }
                                cfg.recent[n - 1] = v;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        cfg.recent.retain(|s| !s.is_empty());
    }
    cfg
}

pub fn save_config(cfg: &Config) {
    let mut out = String::from("[UI]\n");
    out.push_str(&format!("lang={}\n", cfg.lang));
    out.push_str(&format!("shortcuts={}\n", cfg.shortcuts));
    out.push_str(&format!("zoom={}\n", cfg.zoom));
    out.push_str(&format!("strip={}\n", cfg.show_strip as i32));
    out.push_str("[Files]\n");
    for (i, f) in cfg.recent.iter().take(8).enumerate() {
        out.push_str(&format!("{}={}\n", i + 1, f));
    }
    if let Some(p) = config_path().parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let _ = std::fs::write(config_path(), out);
}

/// Language table: section-qualified keys plus bare keys.
pub struct Lang {
    pub map: HashMap<String, String>,
}

impl Lang {
    pub fn load(lang: &str) -> Self {
        let dir = resource_dir().join("Lang");
        let mut map = HashMap::new();
        for file in ["en".to_string(), lang.to_string()] {
            if let Ok(txt) = std::fs::read_to_string(dir.join(format!("{file}.ini"))) {
                for (sec, entries) in parse_ini_sections(&txt) {
                    for (k, v) in entries {
                        let text = v.split(',').next().unwrap_or("").to_string();
                        if text.is_empty() {
                            continue;
                        }
                        map.insert(format!("{sec}.{k}"), text.clone());
                        map.insert(k, text);
                    }
                }
            }
        }
        Lang { map }
    }
    pub fn tr(&self, key: &str, fallback: &str) -> String {
        self.map.get(key).cloned().unwrap_or_else(|| fallback.to_string())
    }
}

pub type Shortcut = (egui::Modifiers, egui::Key);

pub fn load_shortcuts(name: &str) -> HashMap<String, Shortcut> {
    let mut map = HashMap::new();
    // built-in defaults
    for (a, m, k) in [
        ("new", egui::Modifiers::CTRL, egui::Key::N),
        ("load", egui::Modifiers::CTRL, egui::Key::O),
        ("save", egui::Modifiers::CTRL, egui::Key::S),
        ("undo", egui::Modifiers::CTRL, egui::Key::Z),
        ("redo", egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::Z),
        ("export", egui::Modifiers::CTRL, egui::Key::E),
    ] {
        map.insert(a.to_string(), (m, k));
    }
    let path = resource_dir().join("Shortcuts").join(format!("{name}.ini"));
    if let Ok(txt) = std::fs::read_to_string(path) {
        for (sec, entries) in parse_ini_sections(&txt) {
            if sec != "Shortcuts" {
                continue;
            }
            for (k, v) in entries {
                if v.is_empty() {
                    map.remove(&k);
                    continue;
                }
                let mut mods = egui::Modifiers::NONE;
                let mut key = None;
                for tok in v.split_whitespace() {
                    match tok.to_lowercase().as_str() {
                        "shift" => mods.shift = true,
                        "ctrl" => mods.ctrl = true,
                        "alt" => mods.alt = true,
                        "meta" | "command" => mods.command = true,
                        _ => {
                            let up = tok.to_uppercase();
                            key = egui::Key::from_name(&up);
                        }
                    }
                }
                if let Some(key) = key {
                    map.insert(k, (mods, key));
                }
            }
        }
    }
    map
}
