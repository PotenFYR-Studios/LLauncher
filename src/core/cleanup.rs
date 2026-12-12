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
}
