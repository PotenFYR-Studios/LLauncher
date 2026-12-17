//! `settings.ini`: the layer's own option file.
//!
//! The file ships with a comment block per option: a description, the accepted
//! values, and when a change takes effect. Parsing those comments means the
//! launcher exposes every option the installed build supports, including ones
//! added after this launcher was written.

use std::path::{Path, PathBuf};

use crate::util;

#[derive(Clone, Debug)]
pub struct Opt {
    pub section: String,
    pub key: String,
    pub label: String,
    pub desc: String,
    pub values: Vec<String>,
    pub effect: String,
    pub value: String,
    pub line: usize,
}

impl Opt {
    pub fn is_default(&self) -> bool {
        self.value.eq_ignore_ascii_case("default")
    }

    pub fn is_toggle(&self) -> bool {
        self.values.len() == 2 && self.values.iter().all(|v| v == "off" || v == "on")
    }

    pub fn needs_restart(&self) -> bool {
        let e = self.effect.to_lowercase();
        e.contains("next start") || e.contains("next launch") || e.contains("restart")
    }

    pub fn env_var(&self) -> Option<String> {
        // Every layer fork uses its own prefix (LARP_, VICTORYX_, VICTORY_,
        // VODKA_); "X wins over it" names the variable, while other names in
        // the text (paths, helpers) are only mentioned.
        const PREFIXES: &[&str] = &["LARP_", "VICTORYX_", "VICTORY_", "VODKA_"];
        let text = match self.effect.rfind(" wins over it") {
            Some(end) => &self.effect[..end],
            None => self.effect.as_str(),
        };
        let mut best: Option<(usize, &str)> = None;
        for prefix in PREFIXES {
            if let Some(i) = text.rfind(prefix)
                && best.is_none_or(|(at, _)| i > at)
            {
                best = Some((i, prefix));
            }
        }
        let (idx, marker) = match best {
            Some(v) => v,
            None => (text.find("LARP_")?, "LARP_"),
        };
        let rest = &self.effect[idx..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.len() > marker.len() { Some(name) } else { None }
    }
}

#[derive(Clone, Default)]
pub struct Catalog {
    pub path: PathBuf,
    pub raw: Vec<String>,
    pub options: Vec<Opt>,
    pub errors: Vec<String>,
}

impl Catalog {
    pub fn load(path: &Path) -> Self {
        let Some(text) = util::read_text(path) else {
            return Self { path: path.to_path_buf(), ..Default::default() };
        };
        let raw: Vec<String> = text.lines().map(str::to_string).collect();
        let mut options = Vec::new();
        let mut errors = Vec::new();
        let mut section = String::from("picture");
        let mut comment: Vec<String> = Vec::new();

        for (idx, line) in raw.iter().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                comment.clear();
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                section = trimmed[1..trimmed.len() - 1].to_string();
                comment.clear();
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix(';') {
                comment.push(rest.trim().to_string());
                continue;
            }
            if trimmed.starts_with('#') {
                comment.push(trimmed.trim_start_matches('#').trim().to_string());
                continue;
            }
            let Some((key, value)) = trimmed.split_once('=') else {
                comment.clear();
                continue;
            };
            let key = key.trim().to_string();
            let value = value.trim().to_string();
            if key.is_empty() {
                comment.clear();
                continue;
            }

            let mut label = String::new();
            let mut desc = String::new();
            let mut values = Vec::new();
            let mut free_text = false;
            let mut effect = String::new();
            for entry in join_wrapped(&comment) {
                if let Some(list) = entry.strip_prefix("Values:") {
                    let (list, tail) = match list.find(". Takes effect") {
                        Some(pos) => (&list[..pos], &list[pos + 2..]),
                        None => (list, ""),
                    };
                    (values, free_text) = parse_values(list);
                    if !tail.is_empty() {
                        effect = tail.to_string();
                    }
                } else if entry.starts_with("Takes effect") {
                    effect = entry.clone();
                } else if desc.is_empty() && !entry.starts_with("The compatibility layer") {
                    // "Resolution. Output size the title renders at: ..." → label + text
                    // "FOV: third person, on foot. Width of the view ..." → label + text
                    if let Some((head, tail)) = entry.split_once(". ") {
                        if head.chars().count() <= 60 && head.split_whitespace().count() <= 9 {
                            label = head.to_string();
                            desc = tail.to_string();
                        } else {
                            desc = entry.clone();
                        }
                    } else {
                        desc = entry.clone();
                    }
                }
            }
            if label.is_empty() {
                label = prettify(&key);
            }
            if values.is_empty() && !free_text {
                errors.push(format!("{key}: no values listed"));
            }
            options.push(Opt {
                section: section.clone(),
                key,
                label,
                desc,
                values,
                effect,
                value,
                line: idx,
            });
            comment.clear();
        }

        Self { path: path.to_path_buf(), raw, options, errors }
    }

    pub fn get(&self, key: &str) -> Option<&Opt> {
        self.options.iter().find(|o| o.key == key)
    }

    pub fn sections(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for opt in &self.options {
            if !out.iter().any(|(s, _)| s == &opt.section) {
                out.push((opt.section.clone(), section_label(&opt.section).to_string()));
            }
        }
        out
    }

    pub fn set(&mut self, key: &str, value: &str) -> bool {
        for opt in &mut self.options {
            if opt.key == key {
                if opt.value == value {
                    return false;
                }
                opt.value = value.to_string();
                if let Some(line) = self.raw.get_mut(opt.line) {
                    *line = format!("{key} = {value}");
                }
                return true;
            }
        }
        false
    }

    pub fn save(&self) -> std::io::Result<()> {
        let mut text = self.raw.join("\n");
        text.push('\n');
        util::write_text(&self.path, &text)
    }

    pub fn changed_count(&self) -> usize {
        self.options.iter().filter(|o| !o.is_default()).count()
    }
}

/// Comment lines as written wrap long text over several lines. Join each
/// description (and a wrapped Values / Takes effect line) back into one entry,
/// so a wrapped description does not lose its tail or turn into the label.
fn join_wrapped(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let starts_new = line.starts_with("Values:") || line.starts_with("Takes effect") || line.starts_with("The compatibility layer");
        let continues = match out.last() {
            None => false,
            Some(prev) if prev.starts_with("The compatibility layer") => false,
            Some(prev) if prev.starts_with("Values:") => prev.ends_with(',') || prev.contains(". Takes effect"),
            Some(_) => true,
        };
        match out.last_mut() {
            Some(prev) if continues && !starts_new => {
                prev.push(' ');
                prev.push_str(line);
            }
            _ => out.push(line.to_string()),
        }
    }
    out
}

/// The list after "Values:". Returns the choices and whether the option takes
/// free text (a path, a number): `default, 0 to 30` becomes 0, 1, ... 30;
/// `default, a folder's path` becomes a text field; `default (off)` is `default`.
fn parse_values(list: &str) -> (Vec<String>, bool) {
    let mut values: Vec<String> = Vec::new();
    let mut free_text = false;
    let push = |v: String, values: &mut Vec<String>| {
        if !v.is_empty() && !values.contains(&v) {
            values.push(v);
        }
    };
    for raw in list.split(',') {
        let mut v = raw.trim().trim_end_matches('.').trim();
        // "default (off)": the note in brackets is not part of the value.
        if let Some(pos) = v.find(" (") && v.ends_with(')') {
            v = v[..pos].trim();
        }
        if v.is_empty() {
            continue;
        }
        if let Some((lo, hi)) = v.split_once(" to ") {
            match (lo.trim().parse::<i64>(), hi.trim().parse::<i64>()) {
                (Ok(lo), Ok(hi)) if lo <= hi && hi - lo <= 100 => {
                    for n in lo..=hi {
                        push(n.to_string(), &mut values);
                    }
                }
                _ => free_text = true,
            }
            continue;
        }
        let lower = v.to_lowercase();
        if lower.starts_with("a ") || lower.starts_with("an ") || lower.starts_with("any ") || lower.contains("path") && lower.contains(' ') {
            free_text = true;
            continue;
        }
        push(v.to_string(), &mut values);
    }
    if free_text {
        // A text field: typing "default" (or nothing) keeps the layer's own.
        values.clear();
    }
    (values, free_text)
}

pub fn section_label(section: &str) -> &str {
    match section {
        "picture" => "Picture & Graphics",
        "untested" => "Title Settings (untested)",
        "layer" => "Layer",
        other => other,
    }
}

pub fn prettify(key: &str) -> String {
    let mut out = String::new();
    for (i, word) in key.split('_').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

/// Find the layer's settings file without hard-coding one machine's layout.
pub fn find_settings_ini(roots: &[PathBuf]) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: usize, found: &mut Option<PathBuf>) {
        if found.is_some() || depth > 4 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut dirs = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                dirs.push(path);
            } else if path.file_name().and_then(|n| n.to_str()) == Some("settings.ini") {
                *found = Some(path.clone());
                return;
            }
        }
        for dir in dirs {
            walk(&dir, depth + 1, found);
        }
    }

    for root in roots {
        if !root.exists() {
            continue;
        }
        let mut found = None;
        walk(root, 0, &mut found);
        if found.is_some() {
            return found;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "\
; Picture section
[picture]

; Resolution. Output size the title renders at.
; Values: default, 3840x2160, 2560x1440. Takes effect at the next start (window). LARP_RESOLUTION wins over it.
resolution = default

; Frame generation. Pictures generated between frames.
; Values: default, off, 2x, 4x, 6x. Takes effect at once. LARP_FRAME_GENERATION wins over it.
frame_generation = default

; Reflections. Quality of reflections.
; Values: default, low, high, ultra. Takes effect at once: the title makes its renderer's resources again.
reflection_quality = low
";

    #[test]
    fn parses_values_effects_and_labels() {
        let dir = std::env::temp_dir().join(format!("larp-settest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, FIXTURE).unwrap();

        let catalog = Catalog::load(&path);
        assert_eq!(catalog.options.len(), 3);

        let resolution = catalog.get("resolution").unwrap();
        assert_eq!(resolution.label, "Resolution");
        assert_eq!(resolution.values.len(), 3);
        assert!(resolution.needs_restart());
        assert_eq!(resolution.env_var().as_deref(), Some("LARP_RESOLUTION"));

        let fg = catalog.get("frame_generation").unwrap();
        assert!(!fg.needs_restart());
        assert_eq!(fg.env_var().as_deref(), Some("LARP_FRAME_GENERATION"));

        assert_eq!(catalog.changed_count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wrapped_comments_ranges_and_free_text() {
        let text = "\
[layer]

; FOV: third person, on foot. Width of the view.
; Values: default, 80, 90. Takes effect at once.
fov_third_on_foot = default

; Keep warmed graphics pipelines resident in system RAM. Enable only on PCs with 64 GB
; or more of installed system RAM.
; Values: default (off), off, on. Takes effect at the next start. LARP_KEEP_GRAPHICS_PIPELINES wins.
keep_graphics_pipelines = default

; Gamma. The picture's gamma.
; Values: default, 0 to 3. Takes effect at once.
gamma = default

; Pipeline cache folder. Where pipelines are kept.
; Values: default, a folder's path. Takes effect at the next start. LARP_PIPELINE_CACHE_DIR wins over it.
pipeline_cache_dir = default
";
        let dir = std::env::temp_dir().join(format!("larp-settest3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, text).unwrap();
        let c = Catalog::load(&path);
        assert_eq!(c.get("fov_third_on_foot").unwrap().label, "FOV: third person, on foot");
        let keep = c.get("keep_graphics_pipelines").unwrap();
        assert_eq!(keep.label, "Keep warmed graphics pipelines resident in system RAM");
        assert!(keep.desc.ends_with("installed system RAM."));
        assert_eq!(keep.values, ["default", "off", "on"]);
        assert_eq!(keep.env_var().as_deref(), Some("LARP_KEEP_GRAPHICS_PIPELINES"));
        assert_eq!(c.get("gamma").unwrap().values, ["default", "0", "1", "2", "3"]);
        let cache = c.get("pipeline_cache_dir").unwrap();
        assert!(cache.values.is_empty());
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_rewrites_only_the_value_line() {
        let dir = std::env::temp_dir().join(format!("larp-settest2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, FIXTURE).unwrap();

        let mut catalog = Catalog::load(&path);
        assert!(catalog.set("frame_generation", "4x"));
        assert!(!catalog.set("frame_generation", "4x"));
        catalog.save().unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("; Values: default, off, 2x, 4x, 6x"));
        assert!(text.contains("frame_generation = 4x"));
        assert!(text.contains("resolution = default"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
