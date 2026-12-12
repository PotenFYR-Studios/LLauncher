//! `linux.env` round-tripping.
//!
//! The launcher never rewrites the user's own lines: every value it owns lives in
//! a clearly marked block at the end of the file. Shell sourcing reads the file
//! top to bottom, so the managed block wins and the user's comments stay intact.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::util;

const BEGIN: &str = "# >>> larp-launcher (managed, rewritten on every change) >>>";
const END: &str = "# <<< larp-launcher <<<";

pub struct EnvFile {
    pub path: PathBuf,
    pub raw: String,
    pub managed: BTreeMap<String, String>,
    pub foreign: BTreeMap<String, String>,
    pub missing: bool,
}

impl EnvFile {
    pub fn load(path: &Path) -> Self {
        let raw = util::read_text(path).unwrap_or_default();
        let missing = !path.exists();
        let mut managed = BTreeMap::new();
        let mut foreign = BTreeMap::new();
        let mut in_block = false;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("# >>> larp-launcher") {
                in_block = true;
                continue;
            }
            if trimmed.starts_with("# <<< larp-launcher") {
                in_block = false;
                continue;
            }
            let Some((key, value)) = parse_assignment(trimmed) else {
                continue;
            };
            if in_block {
                managed.insert(key, value);
            } else {
                foreign.insert(key, value);
            }
        }
        Self { path: path.to_path_buf(), raw, managed, foreign, missing }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.managed
            .get(key)
            .or_else(|| self.foreign.get(key))
            .map(String::as_str)
    }

    pub fn set(&mut self, key: &str, value: Option<&str>) {
        match value {
            Some(v) => {
                self.managed.insert(key.to_string(), v.to_string());
            }
            None => {
                self.managed.remove(key);
            }
        }
    }

    pub fn is_managed(&self, key: &str) -> bool {
        self.managed.contains_key(key)
    }

    /// Keys also set outside the managed block (the managed value still wins).
    pub fn shadowed(&self, key: &str) -> bool {
        self.foreign.contains_key(key) && self.managed.contains_key(key)
    }

    pub fn save(&self) -> std::io::Result<()> {
        let mut text = strip_block(&self.raw);
        if !text.ends_with('\n') && !text.is_empty() {
            text.push('\n');
        }
        if !self.managed.is_empty() {
            text.push('\n');
            text.push_str(BEGIN);
            text.push('\n');
            for (key, value) in &self.managed {
                text.push_str(&format!("export {key}={}\n", shell_value(value)));
            }
            text.push_str(END);
            text.push('\n');
        }
        util::write_text(&self.path, &text)
    }

    /// The environment the launch command should carry: everything the file
    /// sets, with the launcher's managed values taking precedence. Passing the
    /// user's own lines explicitly makes launches behave the same on Windows,
    /// where the file is not sourced by a shell.
    pub fn environment(&self) -> Vec<(String, String)> {
        let mut merged = self.foreign.clone();
        for (key, value) in &self.managed {
            merged.insert(key.clone(), value.clone());
        }
        merged
            .into_iter()
            .map(|(key, value)| {
                // The shell would expand these when sourcing the file; do the
                // same so a Windows launch sees the same value.
                if value.contains('$') || value.starts_with('~') {
                    (key, crate::util::expand_path(&value).display().to_string())
                } else {
                    (key, value)
                }
            })
            .collect()
    }
}

fn shell_value(value: &str) -> String {
    // Plain values stay unquoted so the file remains readable; anything the
    // shell would treat specially (spaces, wildcards, ~, $) is single-quoted.
    if value.is_empty() {
        return "''".to_string();
    }
    let plain = value.chars().all(|c| {
        c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '+' | ',' | '%' | '=')
    });
    if plain && !value.starts_with('~') {
        value.to_string()
    } else {
        util::shell_quote(value)
    }
}

fn strip_block(raw: &str) -> String {
    let mut out = String::new();
    let mut in_block = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("# >>> larp-launcher") {
            in_block = true;
            continue;
        }
        if trimmed.starts_with("# <<< larp-launcher") {
            in_block = false;
            continue;
        }
        if !in_block {
            out.push_str(line);
            out.push('\n');
        }
    }
    // Drop the blank line we add before the block.
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

fn parse_assignment(line: &str) -> Option<(String, String)> {
    let line = line.trim_start_matches("export ").trim();
    if line.starts_with('#') || !line.contains('=') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let mut value = value.trim().to_string();
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        value = value[1..value.len() - 1].to_string();
    }
    Some((key.to_string(), value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_block_round_trips_and_keeps_comments() {
        let dir = std::env::temp_dir().join(format!("larp-envtest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("linux.env");
        std::fs::write(
            &path,
            "# my note\nLARP_GAME_EXE=\"/games/game.exe\"\nexport LARP_PROMPTS=\"auto\"\n",
        )
        .unwrap();

        let mut env = EnvFile::load(&path);
        assert_eq!(env.foreign.get("LARP_PROMPTS").map(String::as_str), Some("auto"));
        assert_eq!(env.get("LARP_PROMPTS"), Some("auto"));

        env.set("LARP_PROMPTS", Some("xbox"));
        env.set("LARP_FRAME_GENERATION", Some("4x"));
        assert!(env.shadowed("LARP_PROMPTS"));
        env.save().unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# my note"));
        assert!(text.contains("LARP_PROMPTS=\"auto\""), "user line is untouched");
        assert!(text.contains("export LARP_PROMPTS=xbox"));
        assert!(text.contains("export LARP_FRAME_GENERATION=4x"));

        let reloaded = EnvFile::load(&path);
        assert_eq!(reloaded.get("LARP_PROMPTS"), Some("xbox"));
        assert_eq!(reloaded.get("LARP_FRAME_GENERATION"), Some("4x"));

        env.set("LARP_PROMPTS", None);
        env.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("larp-launcher (managed") || text.contains("LARP_FRAME_GENERATION"));
        let managed = text.split("# >>> larp-launcher").nth(1).unwrap_or("");
        assert!(!managed.contains("LARP_PROMPTS=xbox"));
        assert!(managed.contains("LARP_FRAME_GENERATION=4x"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
