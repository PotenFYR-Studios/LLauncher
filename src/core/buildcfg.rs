//! What the active build can do, and its own settings file.
//!
//! Builds differ: Larp reads LARP_* variables and settings.ini, VIctory-style
//! builds read run.conf described by run.conf.default, others have only a
//! start script. The launcher scans the active build once (cached by file size
//! and time) and greys out everything that build does not understand.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use crate::library::Layout;
use crate::util;

#[derive(Clone, Debug, Default)]
pub struct Caps {
    pub name: String,
    pub layout: Option<Layout>,
    /// Environment keys the build's binaries or scripts mention.
    pub keys: BTreeSet<String>,
    /// Whether keys were found at all (if not, nothing is greyed by key).
    pub scanned: bool,
    pub larp: bool,
    pub schema: Option<Schema>,
}

impl Caps {
    /// Does the active build understand this variable? Unknown builds say yes
    /// to everything, so a missing scan never blocks the user.
    pub fn supports(&self, key: &str) -> bool {
        !self.scanned || self.keys.contains(key)
    }

    pub fn why_not(&self, key: &str) -> String {
        format!("{} does not read {key}; this option has no effect on it.", if self.name.is_empty() { "The active build" } else { &self.name })
    }
}

fn scan_ascii_keys(data: &[u8], prefixes: &[&str], out: &mut BTreeSet<String>) {
    // Builds sometimes pack constant names end to end ("LARP_CONTROLSLARP_PROMPTS")
    // in a string table, so search for each prefix anywhere and split a run at
    // the next vendor-tag prefix.
    const BOUNDARY: &[&str] = &["LARP_", "VODKA_", "VICTORY_", "VICTORYX_", "VKD3D_", "DXVK_", "RADV_", "MESA_", "STEAM_COMPAT_"];
    for prefix in prefixes {
        let p = prefix.as_bytes();
        if p.is_empty() || data.len() < p.len() {
            continue;
        }
        let first = p[0];
        let mut i = 0;
        while i + p.len() <= data.len() {
            if data[i] == first && &data[i..i + p.len()] == p {
                let start = i;
                let mut end = i + p.len();
                while end < data.len() && (data[end].is_ascii_uppercase() || data[end].is_ascii_digit() || data[end] == b'_') {
                    if BOUNDARY.iter().any(|b| data[end..].starts_with(b.as_bytes())) {
                        break;
                    }
                    end += 1;
                }
                let word = &data[start..end];
                if word.len() >= 6 && word.len() <= 64
                    && !word.ends_with(b"_")
                    && let Ok(w) = std::str::from_utf8(word) {
                        out.insert(w.to_string());
                    }
                i = end.max(i + 1);
            } else {
                i += 1;
            }
        }
    }
}

type CapsKey = (PathBuf, u64, u64);

fn cache() -> &'static std::sync::Mutex<HashMap<CapsKey, BTreeSet<String>>> {
    static C: std::sync::OnceLock<std::sync::Mutex<HashMap<CapsKey, BTreeSet<String>>>> = std::sync::OnceLock::new();
    C.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

fn keys_of(path: &Path, prefixes: &[&str]) -> BTreeSet<String> {
    let Ok(meta) = fs::metadata(path) else { return BTreeSet::new() };
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let key = (path.to_path_buf(), meta.len(), mtime);
    if let Some(found) = cache().lock().ok().and_then(|c| c.get(&key).cloned()) {
        return found;
    }
    let mut out = BTreeSet::new();
    if let Ok(data) = fs::read(path) {
        scan_ascii_keys(&data, prefixes, &mut out);
        // UTF-16 strings in Windows binaries: drop the zero bytes and scan again.
        if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false) {
            let narrowed: Vec<u8> = data.chunks(2).filter(|c| c.len() == 2 && c[1] == 0).map(|c| c[0]).collect();
            scan_ascii_keys(&narrowed, prefixes, &mut out);
        }
    }
    if let Ok(mut c) = cache().lock() {
        c.insert(key, out.clone());
    }
    out
}

/// Scan a build folder. Run on a worker thread: larp.exe is ~20 MB.
pub fn scan(root: &Path, layout: Option<Layout>, name: &str) -> Caps {
    let layout = layout.unwrap_or_else(|| crate::library::detect_layout(root));
    let mut caps = Caps { name: name.to_string(), layout: Some(layout.clone()), ..Default::default() };
    const PREFIXES: &[&str] = &[
        "LARP_", "VODKA_", "VICTORY_", "VICTORYX_", "VKD3D_", "DXVK_", "PROTON", "RADV_", "MESA_", "WINE",
        "STEAM_COMPAT_", "SDL_", "GAME_", "GTA_",
    ];
    let scan_exe = |path: &Path, keys: &mut BTreeSet<String>| {
        if path.is_file() {
            keys.extend(keys_of(path, PREFIXES));
        }
    };
    match &layout {
        Layout::Larp => {
            caps.larp = true;
            let mut files = vec![root.join("bin").join("larp.exe")];
            for f in ["linux/run.sh", "linux/common.sh", "linux/setup.sh"] {
                files.push(root.join(f));
            }
            for f in files {
                caps.keys.extend(keys_of(&f, PREFIXES));
            }
            // Keys only the launcher itself uses are always fine.
            for k in ["LARP_GAME_EXE", "LARP_LINUX_CONFIG", "LARP_LINUX_DATA", "LARP_LINUX_CACHE", "LARP_LINUX_GPU", "VKD3D_FILTER_DEVICE_NAME", "DXVK_FILTER_DEVICE_NAME"] {
                caps.keys.insert(k.to_string());
            }
            caps.schema = Schema::find(root);
        }
        Layout::Script { script } => {
            let script_path = root.join(script);
            let dir = script_path.parent().map(Path::to_path_buf).unwrap_or_else(|| root.to_path_buf());
            // A wrapper script usually shares its environment with siblings
            // (common.sh, setup.sh) and with the runtime executable it starts.
            for file in [&script_path] {
                caps.keys.extend(keys_of(file, PREFIXES));
            }
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let lower = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if path.is_file() && (lower.ends_with(".sh") || lower.ends_with(".env")) {
                        caps.keys.extend(keys_of(&path, PREFIXES));
                    }
                }
            }
            for base in [root.to_path_buf(), root.join("bin")] {
                if let Ok(entries) = fs::read_dir(&base) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_file() && path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
                            scan_exe(&path, &mut caps.keys);
                        }
                    }
                }
            }
            caps.schema = Schema::find(&dir).or_else(|| Schema::find(root));
            if let Some(schema) = &caps.schema {
                for item in &schema.items {
                    caps.keys.insert(item.key.clone());
                }
            }
        }
        Layout::Exe { exe } => {
            scan_exe(&root.join(exe), &mut caps.keys);
            caps.schema = Schema::find(root);
        }
        Layout::Native { file } => {
            scan_exe(&root.join(file), &mut caps.keys);
            caps.schema = Schema::find(root);
        }
        Layout::Source { .. } | Layout::Unknown => {
            caps.schema = Schema::find(root);
        }
    }
    caps.scanned = caps.keys.len() > 8 || caps.schema.is_some();
    caps
}

// ---------------------------------------------------------------------------
// Settings schema: comment-described KEY=default lines
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub key: String,
    pub label: String,
    pub group: String,
    pub desc: String,
    pub default: String,
    pub choices: Vec<String>,
}

impl Item {
    pub fn is_bool(&self) -> bool {
        self.choices.is_empty() && (self.default.is_empty() || self.default == "0" || self.default == "1")
            && (self.desc.to_lowercase().contains("1 ") || self.label.len() < 40)
            && !self.key.ends_with("_DIR")
            && !self.key.ends_with("_PATH")
            && !self.key.contains("RES")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Schema {
    /// The file that describes the options.
    pub source: PathBuf,
    /// The file the user's values go in.
    pub values_path: PathBuf,
    pub items: Vec<Item>,
}

impl Schema {
    /// run.conf.default (+ run.conf) or linux/config.example.env (+ the user's linux.env).
    pub fn find(dir: &Path) -> Option<Schema> {
        for (schema, values) in [
            ("run.conf.default", "run.conf"),
            ("config.default", "config"),
            ("settings.conf.default", "settings.conf"),
            (".env.example", ".env"),
        ] {
            let s = dir.join(schema);
            if s.is_file() {
                return Some(Schema { source: s.clone(), values_path: dir.join(values), items: parse(&util::read_text(&s).unwrap_or_default()) });
            }
        }
        None
    }

    pub fn groups(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for i in &self.items {
            if !out.contains(&i.group) {
                out.push(i.group.clone());
            }
        }
        out
    }
}

pub fn parse(text: &str) -> Vec<Item> {
    let mut items = Vec::new();
    let mut group = "General".to_string();
    let mut desc: Vec<String> = Vec::new();
    let mut label = String::new();
    let mut choices: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            desc.clear();
            label.clear();
            choices.clear();
            continue;
        }
        if let Some(c) = line.strip_prefix('#') {
            let c = c.trim();
            if let Some(g) = c.strip_prefix("group:") {
                group = g.trim().to_string();
                desc.clear();
            } else if let Some(l) = c.strip_prefix("label:") {
                label = l.trim().to_string();
            } else if let Some(ch) = c.strip_prefix("choices:") {
                choices = ch.split('|').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            } else if let Some((k, v)) = assignment(c) {
                // A commented example assignment ("# KEY=value") documents a key too.
                items.push(Item {
                    label: if label.is_empty() { k.clone() } else { std::mem::take(&mut label) },
                    key: k,
                    group: group.clone(),
                    desc: desc.join(" "),
                    default: v,
                    choices: std::mem::take(&mut choices),
                });
                desc.clear();
            } else {
                desc.push(c.to_string());
            }
            continue;
        }
        if let Some((k, v)) = assignment(line) {
            items.push(Item {
                label: if label.is_empty() { k.clone() } else { std::mem::take(&mut label) },
                key: k,
                group: group.clone(),
                desc: desc.join(" "),
                default: v,
                choices: std::mem::take(&mut choices),
            });
            desc.clear();
        }
    }
    let mut seen = BTreeSet::new();
    items.retain(|i| seen.insert(i.key.clone()));
    items
}

fn assignment(line: &str) -> Option<(String, String)> {
    let line = line.trim().trim_start_matches("export ").trim();
    let (k, v) = line.split_once('=')?;
    let k = k.trim();
    if k.is_empty() || !k.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') || !k.chars().next()?.is_ascii_uppercase() {
        return None;
    }
    let v = v.split(" #").next().unwrap_or(v).trim().trim_matches('"').trim_matches('\'').to_string();
    Some((k.to_string(), v))
}

/// Values set in a KEY=value file (later lines win).
pub fn read_values(path: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in util::read_text(path).unwrap_or_default().lines() {
        let t = line.trim();
        if t.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = assignment(t) {
            out.insert(k, v);
        }
    }
    out
}

/// Set (or with None remove) one key, keeping every other line and comment.
pub fn write_value(path: &Path, key: &str, value: Option<&str>) -> Result<(), String> {
    let text = util::read_text(path).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    let mut done = false;
    for line in text.lines() {
        let t = line.trim();
        let is_key = !t.starts_with('#') && assignment(t).map(|(k, _)| k == key).unwrap_or(false);
        if is_key {
            if let (Some(v), false) = (value, done) {
                lines.push(format!("{key}={}", quote(v)));
                done = true;
            }
            continue;
        }
        lines.push(line.to_string());
    }
    if let (Some(v), false) = (value, done) {
        lines.push(format!("{key}={}", quote(v)));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    util::write_text(path, &out).map_err(|e| e.to_string())
}

fn quote(v: &str) -> String {
    if v.chars().any(|c| c.is_whitespace() || "\"'$`\\;&|<>".contains(c)) {
        util::shell_quote(v)
    } else {
        v.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_described_keys() {
        let items = parse(
            "# group: Graphics\n\n# Output size.\n# choices: 1920x1080|2560x1440\n# label: Output resolution\nVICTORY_OUTPUT=2560x1440\n\n# Borderless.\n# label: Fullscreen\nVICTORY_FULLSCREEN=\n# LARP_FRAME_RATE=\"60\"\n",
        );
        assert_eq!(items[0].key, "VICTORY_OUTPUT");
        assert_eq!(items[0].group, "Graphics");
        assert_eq!(items[0].choices, vec!["1920x1080", "2560x1440"]);
        assert_eq!(items[0].label, "Output resolution");
        assert_eq!(items[1].label, "Fullscreen");
        assert_eq!(items[2].key, "LARP_FRAME_RATE");
        assert_eq!(items[2].default, "60");
    }

    #[test]
    fn scans_keys_from_bytes() {
        let mut out = BTreeSet::new();
        scan_ascii_keys(b"xx LARP_EVEN_PACING\0LARP_NO_TEARING;FOO_BAR LARP_", &["LARP_"], &mut out);
        assert!(out.contains("LARP_EVEN_PACING") && out.contains("LARP_NO_TEARING"));
        assert!(!out.contains("FOO_BAR"));
    }

    #[test]
    fn scans_packed_concatenated_keys() {
        let mut out = BTreeSet::new();
        scan_ascii_keys(
            b"junkLARP_CONTROLSLARP_PROMPTSLARP_GAME_DIRtail",
            &["LARP_"],
            &mut out,
        );
        assert!(out.contains("LARP_CONTROLS"));
        assert!(out.contains("LARP_PROMPTS"));
        assert!(out.contains("LARP_GAME_DIR"));
    }

    #[test]
    fn writes_values_in_place() {
        let p = std::env::temp_dir().join(format!("llauncher-cfg-{}", std::process::id()));
        fs::write(&p, "# keep\nA=1\nB=2\n").unwrap();
        write_value(&p, "A", Some("3")).unwrap();
        write_value(&p, "B", None).unwrap();
        write_value(&p, "C", Some("x y")).unwrap();
        let t = fs::read_to_string(&p).unwrap();
        assert_eq!(t, "# keep\nA=3\nC='x y'\n");
        let _ = fs::remove_file(&p);
    }
}
