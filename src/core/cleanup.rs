//! Cache/log inventory and cleanup.

use std::path::{Path, PathBuf};

use crate::state::State;
use crate::util;

pub struct Item {
    pub label: String,
    pub path: PathBuf,
    pub note: String,
    pub safe: bool,
}

pub fn items(state: &State) -> Vec<Item> {
    let cache = state.cache_dir();
    let data = state.data_dir();
    let mut out = Vec::new();

    let push = |out: &mut Vec<Item>, label: &str, path: PathBuf, note: &str, safe: bool| {
        if path.exists() {
            out.push(Item {
                label: label.to_string(),
                path,
                note: note.to_string(),
                safe,
            });
        }
    };

    push(
        &mut out,
        "Compiled pipelines",
        cache.join("pipelines"),
        "Driver blobs for shaders already seen. Rebuilt on demand; deleting is safe but the next scenes recompile.",
        true,
    );
    push(
        &mut out,
        "DirectStorage cache",
        cache.join("dstorage"),
        "Streamed asset cache. Deleting frees the most space; assets are read from the game archives again.",
        true,
    );
    push(
        &mut out,
        "Translated shaders",
        cache.join("shaders"),
        "The layer's shader translation output. Rebuilt on the next run (this is the slow first start).",
        true,
    );
    push(
        &mut out,
        "Decoded images",
        cache.join("images"),
        "Texture throughput cache. Safe to delete.",
        true,
    );
    push(
        &mut out,
        "GL shader cache",
        cache.join("gl-shader-cache"),
        "Mesa's OpenGL cache (used by some overlays). Safe to delete.",
        true,
    );
    push(
        &mut out,
        "Update downloads",
        cache.join("updates"),
        "Downloaded release zips and rollback archives.",
        true,
    );
    push(
        &mut out,
        "Proton prefix",
        data.join("pfx"),
        "The Windows environment: registry, installed DLLs, saves. Deleting forces a fresh setup (linux/setup.sh).",
        false,
    );
    if let Ok(entries) = std::fs::read_dir(&data) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".log") || name.ends_with(".log.old") {
                out.push(Item {
                    label: format!("Log: {name}"),
                    path: entry.path(),
                    note: "Run log. zip-logs bundles these for a bug report.".into(),
                    safe: true,
                });
            }
        }
    }
    out
}


/// Delete a large folder on a worker thread, with progress and a detailed
/// error. Cancelling leaves the remaining files in place; the caller keeps its
/// library entry so it can retry.
pub fn delete_with_progress(
    path: &Path,
    tx: &std::sync::mpsc::Sender<crate::procs::TaskMsg>,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(u64, u64), String> {
    use crate::procs::TaskMsg;

    if std::fs::symlink_metadata(path).is_err() {
        return Ok((0, 0));
    }
    let (total_files, total_bytes) = count_tree(path);
    let mut state = DeleteState { tx, cancel, done: 0, total: total_files.max(1), since_tick: 0 };
    let _ = tx.send(TaskMsg::Progress(0.01, format!("Deleting {}", path.display())));
    remove_tree(path, &mut state)?;
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(format!(
            "{} still exists after the delete finished; something is recreating or holding it.",
            path.display()
        ));
    }
    Ok((total_bytes, total_files))
}

struct DeleteState<'a> {
    tx: &'a std::sync::mpsc::Sender<crate::procs::TaskMsg>,
    cancel: &'a std::sync::atomic::AtomicBool,
    done: u64,
    total: u64,
    since_tick: u64,
}

fn remove_tree(path: &Path, state: &mut DeleteState<'_>) -> Result<(), String> {
    use crate::procs::TaskMsg;
    use std::sync::atomic::Ordering;

    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("could not inspect {}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        std::fs::remove_file(path)
            .or_else(|_| std::fs::remove_dir(path))
            .map_err(|e| format!("could not remove the link {}: {e}", path.display()))?;
        return Ok(());
    }
    if meta.is_dir() {
        let entries = std::fs::read_dir(path)
            .map_err(|e| format!("could not read {}: {e}", path.display()))?;
        for entry in entries {
            if state.cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            let entry = entry.map_err(|e| format!("could not read {}: {e}", path.display()))?;
            remove_tree(&entry.path(), state)?;
        }
        std::fs::remove_dir(path).map_err(|e| {
            format!(
                "could not remove the folder {}\n{e}\n\nClose the game, a file manager or a terminal inside it, then retry.",
                path.display()
            )
        })?;
        return Ok(());
    }
    std::fs::remove_file(path)
        .map_err(|e| format!("could not delete the file {}: {e}", path.display()))?;
    state.done += 1;
    state.since_tick += 1;
    if state.since_tick >= 64 || state.done == state.total {
        state.since_tick = 0;
        let _ = state.tx.send(TaskMsg::Progress(
            (state.done as f32 / state.total as f32).clamp(0.01, 0.99),
            format!("Deleting · {}/{} files", state.done, state.total),
        ));
    }
    Ok(())
}

fn count_tree(path: &Path) -> (u64, u64) {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return (0, 0) };
    if meta.file_type().is_symlink() {
        return (0, meta.len());
    }
    if !meta.is_dir() {
        return (1, meta.len());
    }
    let mut files = 0;
    let mut bytes = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let (f, b) = count_tree(&entry.path());
            files += f;
            bytes += b;
        }
    }
    (files, bytes)
}

/// Delete a file or folder and report exactly what stopped it. The caller keeps
/// its bookkeeping entry until this returns `Ok`.
pub fn delete(path: &Path) -> Result<u64, String> {
    if std::fs::symlink_metadata(path).is_err() {
        return Ok(0);
    }
    let bytes = util::dir_size(path, 8);
    // A symlink is removed as a link; never follow it into someone else's tree.
    let is_link = std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    if is_link {
        std::fs::remove_file(path)
            .or_else(|_| std::fs::remove_dir(path))
            .map_err(|e| format!("could not remove the link {}: {e}", path.display()))?;
        return Ok(bytes);
    }
    if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| {
            format!(
                "could not delete the folder {}\n{e}\n\nClose the game, a file manager or any terminal inside it, then retry. Read-only files can also block this.",
                path.display()
            )
        })?;
    } else {
        std::fs::remove_file(path)
            .map_err(|e| format!("could not delete the file {}: {e}", path.display()))?;
    }
    if path.exists() {
        return Err(format!(
            "{} still exists after the delete finished; something is recreating or holding it.",
            path.display()
        ));
    }
    Ok(bytes)
}

pub fn open_folder(path: &Path) {
    if !path.exists() {
        let _ = std::fs::create_dir_all(path);
    }
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    let _ = path;
}

// ---------------------------------------------------------------------------
// Smart cleanup: free disk space by deleting the caches least likely to be
// used again. Only caches that rebuild themselves are touched.
// ---------------------------------------------------------------------------

/// Cache folders that the game rebuilds on its own when they are missing.
pub const REBUILDABLE: &[&str] = &["shaders", "pipelines", "dstorage", "images", "gl-shader-cache"];

/// How a build has been used, for ranking its caches.
#[derive(Clone, Debug)]
pub struct BuildUse {
    pub id: String,
    pub name: String,
    /// Its cache folder for the version it is at now.
    pub cache: PathBuf,
    /// Unix seconds it was last played (or added).
    pub last: u64,
    /// Sessions in the last 30 days.
    pub plays30: u32,
    /// Active or running: never cleaned.
    pub protected: bool,
}

/// A cache folder that could be cleaned, with how likely it is to be reused.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub path: PathBuf,
    pub label: String,
    /// 0 = never needed again, 1 = in daily use.
    pub score: f64,
}

/// Chance-like score that a cache is used again soon: recency (two-week
/// decay) and frequency (plays in the last month), cut for caches of
/// versions that a build has already moved past.
pub fn reuse_score(days_since: f64, plays30: u32, superseded: bool) -> f64 {
    let recency = (-days_since.max(0.0) / 14.0).exp();
    let frequency = 1.0 - (-(plays30 as f64) / 3.0).exp();
    let s = 0.6 * recency + 0.4 * frequency;
    if superseded { s * 0.2 } else { s }
}

fn modified_secs(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Every own-cache folder under `<cache base>/builds`, ranked least useful
/// first: folders of removed builds, then old versions, then by reuse.
/// Protected builds are left out entirely.
pub fn candidates(cache_base: &Path, builds: &[BuildUse], now: u64) -> Vec<Candidate> {
    let root = cache_base.join("builds");
    let mut out: Vec<Candidate> = Vec::new();
    let protected: Vec<&PathBuf> = builds.iter().filter(|b| b.protected).map(|b| &b.cache).collect();
    let days = |t: u64| now.saturating_sub(t) as f64 / 86_400.0;
    for b in builds {
        if !b.cache.starts_with(&root) {
            continue; // shared storage: never cleaned automatically
        }
        if !b.protected && !out.iter().any(|c| c.path == b.cache) && b.cache.is_dir() {
            out.push(Candidate { path: b.cache.clone(), label: b.name.clone(), score: reuse_score(days(b.last), b.plays30, false) });
        }
        // Folders of versions this build has moved past.
        let build_root = root.join(&b.id);
        if b.cache != build_root
            && let Ok(entries) = std::fs::read_dir(&build_root)
        {
            for e in entries.flatten() {
                let p = e.path();
                if p == b.cache || !p.is_dir() || protected.contains(&&p) {
                    continue;
                }
                let name = e.file_name().to_string_lossy().trim_start_matches("v-").to_string();
                out.push(Candidate {
                    label: format!("{} (old version {name})", b.name),
                    score: reuse_score(days(modified_secs(&p).min(b.last.max(1))), 0, true),
                    path: p,
                });
            }
        }
    }
    // Folders of builds that are no longer in the library.
    if let Ok(entries) = std::fs::read_dir(&root) {
        for e in entries.flatten() {
            let id = e.file_name().to_string_lossy().to_string();
            if e.path().is_dir() && !builds.iter().any(|b| b.id == id) {
                out.push(Candidate { path: e.path(), label: format!("{id} (removed build)"), score: 0.0 });
            }
        }
    }
    out.sort_by(|a, b| a.score.total_cmp(&b.score));
    out
}

/// Deletes the rebuildable caches inside `dir` (and inside its version
/// folders), then the folders left empty. Returns the bytes freed.
pub fn clean_rebuildable(dir: &Path) -> u64 {
    let mut freed = 0;
    let mut targets: Vec<PathBuf> = REBUILDABLE.iter().map(|s| dir.join(s)).collect();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("v-") {
                targets.extend(REBUILDABLE.iter().map(|s| e.path().join(s)));
            }
        }
    }
    for t in targets {
        if t.exists()
            && let Ok(b) = delete(&t)
        {
            freed += b;
        }
    }
    // Remove folders that are now empty (version folders, then the dir).
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let _ = std::fs::remove_dir(e.path());
        }
    }
    let _ = std::fs::remove_dir(dir);
    freed
}

/// Cleans candidates, least useful first, until `need` bytes are freed.
/// Runs on a worker thread. Returns the bytes freed and what was cleaned.
pub fn free_space(cands: &[Candidate], need: u64) -> (u64, Vec<String>) {
    let mut freed = 0;
    let mut cleaned = Vec::new();
    for c in cands {
        if freed >= need {
            break;
        }
        let b = clean_rebuildable(&c.path);
        if b > 0 {
            freed += b;
            cleaned.push(c.label.clone());
        }
    }
    (freed, cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::channel;

    #[test]
    fn deletes_a_tree_with_progress() {
        let root = std::env::temp_dir().join(format!("llauncher-del-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/b/file.bin"), b"12345").unwrap();
        std::fs::write(root.join("top.txt"), b"hello").unwrap();
        let (tx, _rx) = channel();
        let cancel = AtomicBool::new(false);
        let (bytes, files) = delete_with_progress(&root, &tx, &cancel).unwrap();
        assert!(!root.exists());
        assert_eq!(files, 2);
        assert!(bytes >= 10);
    }

    #[test]
    fn reuse_score_ranks_recent_and_frequent_higher() {
        assert!(reuse_score(1.0, 5, false) > reuse_score(20.0, 5, false));
        assert!(reuse_score(5.0, 6, false) > reuse_score(5.0, 0, false));
        assert!(reuse_score(1.0, 5, true) < reuse_score(60.0, 0, false) + 0.2);
        assert!(reuse_score(0.0, 100, false) <= 1.0);
    }

    #[test]
    fn ranks_removed_and_old_versions_first_and_keeps_protected() {
        let base = std::env::temp_dir().join(format!("llauncher-smartclean-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let b = base.join("builds");
        for d in ["gone/shaders", "clone/v-aaa/shaders", "clone/v-bbb/shaders", "rel/shaders", "act/shaders"] {
            std::fs::create_dir_all(b.join(d)).unwrap();
            std::fs::write(b.join(d).join("blob"), b"0123456789").unwrap();
        }
        std::fs::write(b.join("clone/v-aaa/settings.keep"), b"x").unwrap();
        let now = 1_800_000_000;
        let use_ = |id: &str, cache: PathBuf, last: u64, plays: u32, protected: bool| BuildUse { id: id.into(), name: id.into(), cache, last, plays30: plays, protected };
        let builds = vec![
            use_("clone", b.join("clone/v-bbb"), now - 86_400, 4, false),
            use_("rel", b.join("rel"), now - 40 * 86_400, 0, false),
            use_("act", b.join("act"), now, 9, true),
        ];
        let c = candidates(&base, &builds, now);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels[0], "gone (removed build)");
        assert!(labels[1].starts_with("clone (old version aaa"), "{labels:?}");
        assert!(!c.iter().any(|c| c.path == b.join("act")));
        // Frees only what is needed, least useful first.
        let (freed, cleaned) = free_space(&c, 15);
        assert!(freed >= 15 && cleaned.len() == 2, "{freed} {cleaned:?}");
        assert!(!b.join("gone").exists());
        assert!(!b.join("clone/v-aaa/shaders").exists() && b.join("clone/v-aaa/settings.keep").exists());
        assert!(b.join("rel/shaders").exists() && b.join("act/shaders").exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
