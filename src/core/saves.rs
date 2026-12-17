//! Shared save vault: one folder that every build and account can use, with
//! backup, restore, export and import.
//!
//! The vault holds a real `saves/` (and, when backing up, a `storage/`) tree.
//! A build joins it by moving its existing saves in and replacing its own
//! folder with a directory link, so the game keeps writing to the same place
//! no matter which build is active. Nothing here follows or deletes through a
//! link it did not create.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::state::State;
use crate::util;

/// One place a build keeps its game saves.
#[derive(Clone, Debug)]
pub struct Location {
    /// Stable key (the saves path).
    pub key: String,
    /// Build or account name shown in the UI.
    pub label: String,
    /// `<title-id>/saves`.
    pub saves: PathBuf,
    /// `<title-id>/storage`, when it exists.
    pub storage: Option<PathBuf>,
    /// The folder exists on disk (or is a link that resolves).
    pub exists: bool,
    /// The saves folder is already the vault's link.
    pub linked: bool,
    /// A link that belongs to someone else; the launcher will not touch it.
    pub foreign_link: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct Backup {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub modified: u64,
}

/// Cheap facts for the Saves page, refreshed a few times a second.
#[derive(Clone, Default)]
pub struct Info {
    pub at: Option<std::time::Instant>,
    pub locations: Vec<Location>,
    pub backups: Vec<Backup>,
    pub vault_saves: PathBuf,
    pub vault_exists: bool,
    pub save_files: usize,
    pub vault_bytes: u64,
    pub last_backup: Option<u64>,
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// Vault root: `…/llauncher/save-vault` or `<portable>/save-vault`.
pub fn vault_dir(state: &State) -> PathBuf {
    if !state.prefs.save_vault.trim().is_empty() {
        return util::expand_path(&state.prefs.save_vault);
    }
    if state.prefs.portable {
        return util::expand_path(&state.prefs.portable_root).join("save-vault");
    }
    crate::platform::default_data_dir()
        .parent()
        .map(|p| p.join("llauncher").join("save-vault"))
        .unwrap_or_else(|| state.config_dir.join("save-vault"))
}

pub fn vault_saves(state: &State) -> PathBuf {
    vault_dir(state).join("saves")
}

pub fn backups_dir(state: &State) -> PathBuf {
    state.base_cache_dir().join("save-backups")
}

/// Default file name used by the export field.
pub fn export_name() -> String {
    "llauncher-saves.zip".into()
}

// ---------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------

/// Every save folder the launcher knows about: the active data folder (and
/// other accounts), plus each library build's own data folder.
pub fn discover(state: &State) -> Vec<Location> {
    let vault = vault_saves(state);
    let mut out: Vec<Location> = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();

    let account_label = state
        .active_account()
        .map(|a| format!("{} (active account)", a.name))
        .unwrap_or_else(|| "Active profile".into());

    // The active data folder, whichever account/portable root is selected.
    push_data_root(&mut out, &mut seen, &vault, &account_label, &state.data_dir().join("data"));

    // Larp builds with separate storage keep their own saves; the common
    // folder (used by shared builds) is listed too when the active build is
    // a separate one, so every save folder can be shared or backed up.
    let base = state.base_data_dir();
    if state.data_dir() != base {
        push_data_root(&mut out, &mut seen, &vault, "Shared-storage builds", &base.join("data"));
    }
    for install in &state.library.installs {
        if install.layout == crate::library::Layout::Larp && install.isolation == crate::library::Isolation::Separate {
            push_data_root(&mut out, &mut seen, &vault, &install.name, &state.build_data_dir(install).join("data"));
        }
    }

    // Other accounts keep their own data folders.
    for account in &state.accounts.entries {
        let active = state.prefs.account.as_deref() == Some(account.slug.as_str());
        if active {
            continue;
        }
        push_data_root(
            &mut out,
            &mut seen,
            &vault,
            &format!("{} (account)", account.name),
            &state.accounts_root.join(&account.slug).join("data"),
        );
    }

    // Builds that keep their game data inside their own folder (script/exe
    // layouts such as Victory). Larp-layout builds use the data folder above.
    for install in &state.library.installs {
        if install.layout == crate::library::Layout::Larp {
            continue;
        }
        for data in [
            state.generic_data_dir(install),
            state.generic_data_dir(install).join("data"),
            install.path.join("local").join("data"),
            install.path.join("data"),
            install.path.join("state").join("data"),
        ] {
            push_data_root(&mut out, &mut seen, &vault, &install.name, &data);
        }
    }
    // Data folders left behind by builds removed from the library; their
    // saves/storage are kept there, so keep them visible and restorable.
    let known: std::collections::HashSet<String> = state.library.installs.iter().map(|i| i.id.clone()).collect();
    if let Ok(entries) = fs::read_dir(state.base_data_dir().join("builds")) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if known.contains(&name) || !entry.path().is_dir() {
                continue;
            }
            for data in [entry.path(), entry.path().join("data")] {
                push_data_root(&mut out, &mut seen, &vault, &format!("Kept saves · {name}"), &data);
            }
        }
    }

    out.sort_by_key(|l| (!l.exists, l.label.to_lowercase()));
    out
}

fn push_data_root(out: &mut Vec<Location>, seen: &mut Vec<PathBuf>, vault: &Path, label: &str, data: &Path) {
    let Ok(entries) = fs::read_dir(data) else { return };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let saves = dir.join("saves");
        if !saves.exists() && !is_link(&saves) {
            continue;
        }
        if seen.iter().any(|p| p == &saves) {
            continue;
        }
        seen.push(saves.clone());
        let storage = dir.join("storage");
        let (linked, foreign) = link_state(&saves, vault);
        let title = entry.file_name().to_string_lossy().to_string();
        out.push(Location {
            key: saves.display().to_string(),
            label: format!("{label} · {title}"),
            exists: saves.exists() || is_link(&saves),
            linked,
            foreign_link: foreign,
            storage: if storage.is_dir() { Some(storage) } else { None },
            saves,
        });
    }
}

/// `(linked to our vault, link somewhere else)`.
fn link_state(path: &Path, vault: &Path) -> (bool, Option<PathBuf>) {
    if !is_link(path) {
        return (false, None);
    }
    let target = fs::read_link(path).unwrap_or_default();
    let target = if target.is_absolute() {
        target
    } else {
        path.parent().map(|p| p.join(&target)).unwrap_or(target)
    };
    let vault = vault.canonicalize().unwrap_or_else(|_| vault.to_path_buf());
    let resolved = target.canonicalize().unwrap_or(target);
    if resolved == vault {
        (true, None)
    } else {
        (false, Some(resolved))
    }
}

/// Where a save folder really is (through the vault link), for comparing
/// whether two builds write the same files.
pub fn real_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Save folders (`data/<title>/saves`) under one game data root.
pub fn saves_under(data_root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(data_root.join("data")) else { return Vec::new() };
    entries
        .flatten()
        .map(|e| e.path().join("saves"))
        .filter(|s| s.exists() || is_link(s))
        .collect()
}

pub fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Linking
// ---------------------------------------------------------------------------

/// Merge every known save folder into the vault and link it back. Labels of
/// the folders that were linked are returned.
pub fn link_all(state: &State) -> Result<(usize, Vec<String>), String> {
    let vault = vault_saves(state);
    fs::create_dir_all(&vault).map_err(|e| format!("could not create {}: {e}", vault.display()))?;
    let mut linked = 0;
    let mut skipped = Vec::new();
    for loc in discover(state) {
        if loc.foreign_link.is_some() || loc.linked {
            continue;
        }
        if !loc.exists {
            continue;
        }
        match link(state, &loc) {
            Ok(()) => linked += 1,
            Err(err) => skipped.push(format!("{}: {err}", loc.label)),
        }
    }
    Ok((linked, skipped))
}

pub fn link(state: &State, loc: &Location) -> Result<(), String> {
    let vault = vault_saves(state);
    fs::create_dir_all(&vault).map_err(|e| format!("could not create {}: {e}", vault.display()))?;
    if loc.foreign_link.is_some() {
        return Err("this folder is a link to somewhere else; move or remove it first".into());
    }
    if loc.linked {
        return Ok(());
    }
    if loc.saves.exists() {
        merge_into(&loc.saves, &vault)?;
        remove_dir(&loc.saves)?;
    }
    if let Some(parent) = loc.saves.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    }
    make_link(&vault, &loc.saves)
}

/// Copy the shared saves back into an independent folder, then drop the link.
pub fn unlink(state: &State, loc: &Location) -> Result<(), String> {
    let vault = vault_saves(state);
    if !loc.linked {
        return Ok(());
    }
    remove_link(&loc.saves)?;
    fs::create_dir_all(&loc.saves).map_err(|e| format!("could not create {}: {e}", loc.saves.display()))?;
    merge_into(&vault, &loc.saves)
}

// ---------------------------------------------------------------------------
// Backups
// ---------------------------------------------------------------------------

/// Zip the vault (or, before sharing, the active save folder) into the cache.
/// `reason` becomes part of the file name, e.g. `manual`, `before-import`.
pub fn backup(state: &State, reason: &str) -> Result<(PathBuf, u64), String> {
    let dir = backups_dir(state);
    fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let stamp = stamp_now();
    let safe: String = reason
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
        .collect();
    let name = if safe.is_empty() {
        format!("saves-{stamp}.zip")
    } else {
        format!("saves-{stamp}-{safe}.zip")
    };
    let path = dir.join(name);

    let vault = vault_saves(state);
    let (source, prefix) = if vault.exists() {
        (vault_dir(state), "")
    } else {
        match discover(state).into_iter().find(|l| l.exists && !l.linked) {
            Some(loc) => (loc.saves.clone(), "saves"),
            None => return Err("there are no saves to back up yet".into()),
        }
    };
    zip_tree(&source, &path, prefix)?;
    prune(&dir, 30);
    let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    Ok((path, bytes))
}

/// Back up one save folder (its `saves/` and `storage/`) before moving it.
pub fn backup_location(state: &State, loc: &Location) -> Result<(PathBuf, u64), String> {
    if !loc.exists || is_link(&loc.saves) {
        return Err("nothing to back up".into());
    }
    let dir = backups_dir(state);
    fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let name = format!("folder-{}-{}.zip", stamp_now(), sanitize(&loc.label));
    let path = dir.join(name);
    let file = fs::File::create(&path).map_err(|e| format!("could not create {}: {e}", path.display()))?;
    let mut writer = zip::ZipWriter::new(file);
    let options: zip::write::SimpleFileOptions =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip_dir(&mut writer, &loc.saves, "saves", options)?;
    if let Some(storage) = &loc.storage {
        zip_dir(&mut writer, storage, "storage", options)?;
    }
    writer.finish().map_err(|e| format!("could not finish zip: {e}"))?;
    prune(&dir, 30);
    let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    Ok((path, bytes))
}

fn sanitize(text: &str) -> String {
    let out: String = text
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = out.trim_matches('-').replace("--", "-");
    if trimmed.is_empty() { "saves".into() } else { trimmed.chars().take(40).collect() }
}

/// Delete the save files in one folder, after zipping them into the backups
/// folder. A shared (linked) folder clears the vault, which every linked build
/// uses. Returns the safety backup and how many entries were removed.
pub fn wipe(state: &State, dir: &Path) -> Result<(PathBuf, usize), String> {
    let real = fs::canonicalize(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if !real.is_dir() {
        return Err(format!("{} is not a folder", real.display()));
    }
    let backups = backups_dir(state);
    fs::create_dir_all(&backups).map_err(|e| format!("could not create {}: {e}", backups.display()))?;
    let zip_path = backups.join(format!("before-delete-{}.zip", stamp_now()));
    {
        let file = fs::File::create(&zip_path).map_err(|e| format!("could not create {}: {e}", zip_path.display()))?;
        let mut writer = zip::ZipWriter::new(file);
        let options: zip::write::SimpleFileOptions =
            zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip_dir(&mut writer, &real, "saves", options)?;
        writer.finish().map_err(|e| format!("could not finish zip: {e}"))?;
    }
    let mut removed = 0;
    for entry in fs::read_dir(&real).map_err(|e| format!("{}: {e}", real.display()))?.flatten() {
        let path = entry.path();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let r = if is_dir { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        r.map_err(|e| format!("could not remove {}: {e}", path.display()))?;
        removed += 1;
    }
    Ok((zip_path, removed))
}

/// Delete all but the newest `keep` backups. Returns how many were deleted.
pub fn prune_backups(state: &State, keep: usize) -> usize {
    let before = list_backups(state).len();
    prune(&backups_dir(state), keep);
    before.saturating_sub(list_backups(state).len())
}

/// Keep only the newest `keep` archives.
fn prune(dir: &Path, keep: usize) {
    let mut found: Vec<(u64, PathBuf)> = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("zip") {
            continue;
        }
        let at = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        found.push((at, path));
    }
    if found.len() <= keep {
        return;
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in found.into_iter().skip(keep) {
        let _ = fs::remove_file(path);
    }
}

pub fn list_backups(state: &State) -> Vec<Backup> {
    let dir = backups_dir(state);
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else { return out };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("zip") {
            continue;
        }
        let meta = entry.metadata().ok();
        let modified = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        out.push(Backup {
            name: path.file_stem().unwrap_or_default().to_string_lossy().to_string(),
            path,
            bytes: meta.map(|m| m.len()).unwrap_or(0),
            modified,
        });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

/// Extract a backup or an imported archive into the vault. Existing files are
/// overwritten; files that are not in the archive stay.
/// Where a restore or import lands: the vault when saves are shared (or no
/// build folder exists yet), otherwise the build's own active save folder, so
/// the game actually sees the restored files.
pub fn restore_target(state: &State) -> PathBuf {
    // The active build's own folder decides: linked means the vault, a real
    // folder means that folder. Only without one do other folders count.
    let active_root = state.data_dir().join("data");
    let locations = discover(state);
    if let Some(loc) = locations.iter().find(|l| l.saves.starts_with(&active_root) && l.exists && l.foreign_link.is_none()) {
        return if loc.linked { vault_dir(state) } else { loc.saves.parent().map(Path::to_path_buf).unwrap_or_else(|| vault_dir(state)) };
    }
    if vault_saves(state).exists() || locations.iter().any(|l| l.linked) {
        return vault_dir(state);
    }
    discover(state)
        .into_iter()
        .find(|l| l.exists && !l.linked && l.foreign_link.is_none())
        .and_then(|l| l.saves.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| vault_dir(state))
}

pub fn restore(state: &State, zip_path: &Path) -> Result<usize, String> {
    let target = restore_target(state);
    fs::create_dir_all(&target).map_err(|e| format!("could not create {}: {e}", target.display()))?;
    let count = extract_into(zip_path, &target)?;
    if count == 0 {
        return Err("the archive did not contain any saves".into());
    }
    Ok(count)
}

/// Import a zip: keep a safety backup of the current vault first.
pub fn import(state: &State, zip_path: &Path) -> Result<(usize, Option<PathBuf>), String> {
    let safety = backup(state, "before-import").ok().map(|(p, _)| p);
    let count = restore(state, zip_path)?;
    Ok((count, safety))
}

/// Write a zip of the vault to a path the user picked.
pub fn export(state: &State, dest: &Path) -> Result<u64, String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    }
    let vault = vault_saves(state);
    if vault.exists() {
        zip_tree(&vault_dir(state), dest, "")?;
    } else if let Some(loc) = discover(state).into_iter().find(|l| l.exists) {
        zip_tree(&loc.saves, dest, "saves")?;
    } else {
        return Err("there are no saves to export yet".into());
    }
    Ok(fs::metadata(dest).map(|m| m.len()).unwrap_or(0))
}

// ---------------------------------------------------------------------------
// Facts shown by the page
// ---------------------------------------------------------------------------

pub fn info(state: &State) -> Info {
    let vault = vault_saves(state);
    let locations = discover(state);
    let backups = list_backups(state);
    // Folder sizes are walked by the launcher's shared SizeCache instead.
    let vault_bytes = 0;
    let save_files = if vault.exists() {
        count_files(&vault, 8)
    } else {
        locations
            .iter()
            .filter(|l| l.exists && !l.linked)
            .map(|l| count_files(&l.saves, 8))
            .sum()
    };
    Info {
        at: Some(std::time::Instant::now()),
        vault_exists: vault.exists(),
        vault_saves: vault,
        locations,
        last_backup: backups.first().map(|b| b.modified),
        backups,
        save_files,
        vault_bytes,
    }
}

fn count_files(dir: &Path, depth: usize) -> usize {
    if depth == 0 {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if is_link(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            n += count_files(&path, depth - 1);
        } else {
            n += 1;
        }
    }
    n
}

// ---------------------------------------------------------------------------
// File dialogs
// ---------------------------------------------------------------------------

/// Ask for a destination zip. Returns `None` when cancelled or when no dialog
/// helper is installed; the caller keeps its editable path field.
pub fn pick_export(default: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        for (program, args) in [
            (
                "zenity",
                vec![
                    "--file-selection".to_string(),
                    "--save".to_string(),
                    "--confirm-overwrite".to_string(),
                    "--file-filter=Save archive|*.zip".to_string(),
                    format!("--filename={}", default.display()),
                ],
            ),
            (
                "kdialog",
                vec![
                    "--getsavefilename".to_string(),
                    default.display().to_string(),
                    "*.zip".to_string(),
                ],
            ),
        ] {
            if crate::procs::which(program).is_none() {
                continue;
            }
            let output = std::process::Command::new(program).args(&args).output().ok()?;
            if !output.status.success() {
                continue;
            }
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !text.is_empty() {
                return Some(PathBuf::from(text));
            }
        }
        None
    }
    #[cfg(windows)]
    {
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d=New-Object System.Windows.Forms.SaveFileDialog; \
             $d.Filter='Save archive|*.zip'; \
             $d.FileName='{}'; \
             if($d.ShowDialog() -eq 'OK'){{$d.FileName}}",
            default.display()
        );
        let output = std::process::Command::new("powershell")
            .args(["-STA", "-NoProfile", "-Command", &script])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if text.is_empty() { None } else { Some(PathBuf::from(text)) }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = default;
        None
    }
}

/// Ask for a zip to import.
pub fn pick_import() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        for (program, args) in [
            (
                "zenity",
                vec![
                    "--file-selection".to_string(),
                    "--file-filter=Save archive|*.zip".to_string(),
                ],
            ),
            (
                "kdialog",
                vec![
                    "--getopenfilename".to_string(),
                    util::home_dir().display().to_string(),
                    "*.zip".to_string(),
                ],
            ),
        ] {
            if crate::procs::which(program).is_none() {
                continue;
            }
            let output = std::process::Command::new(program).args(&args).output().ok()?;
            if !output.status.success() {
                continue;
            }
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !text.is_empty() {
                return Some(PathBuf::from(text));
            }
        }
        None
    }
    #[cfg(windows)]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; \
             $d=New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Filter='Save archive|*.zip'; \
             if($d.ShowDialog() -eq 'OK'){$d.FileName}";
        let output = std::process::Command::new("powershell")
            .args(["-STA", "-NoProfile", "-Command", script])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if text.is_empty() { None } else { Some(PathBuf::from(text)) }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

// ---------------------------------------------------------------------------
// Filesystem helpers
// ---------------------------------------------------------------------------

fn stamp_now() -> String {
    // 2026-12-11 01:23 -> 20261211-0123, readable in a file manager.
    let secs = util::now_secs();
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (y, m, d) = civil(days as i64);
    format!("{y:04}{m:02}{d:02}-{:02}{:02}", rem / 3600, (rem % 3600) / 60)
}

/// Days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn make_link(target: &Path, link: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
            .map_err(|e| format!("could not link {}: {e}", link.display()))
    }
    #[cfg(windows)]
    {
        if std::os::windows::fs::symlink_dir(target, link).is_ok() {
            return Ok(());
        }
        // Junction: works without Developer Mode or administrator rights.
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .status()
            .map_err(|e| format!("could not link {}: {e}", link.display()))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("could not create a junction at {}", link.display()))
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        Err("save links are not supported on this platform".into())
    }
}

fn remove_link(link: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        fs::remove_file(link).map_err(|e| format!("could not remove link {}: {e}", link.display()))
    }
    #[cfg(windows)]
    {
        fs::remove_dir(link).or_else(|_| fs::remove_file(link)).map_err(|e| {
            format!("could not remove link {}: {e}", link.display())
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = link;
        Err("save links are not supported on this platform".into())
    }
}

/// Remove a real (non-link) directory tree, refusing to follow a link.
fn remove_dir(path: &Path) -> Result<(), String> {
    if is_link(path) {
        return Err(format!("refusing to delete the link at {}", path.display()));
    }
    fs::remove_dir_all(path).map_err(|e| format!("could not move {}: {e}", path.display()))
}

/// Copy `from` into `to`, keeping the newer copy of a file and never deleting
/// anything already in `to`. Links are followed at the top level only.
fn merge_into(from: &Path, to: &Path) -> Result<(), String> {
    if !from.exists() {
        return Ok(());
    }
    fs::create_dir_all(to).map_err(|e| format!("could not create {}: {e}", to.display()))?;
    let entries = fs::read_dir(from).map_err(|e| format!("could not read {}: {e}", from.display()))?;
    for entry in entries.flatten() {
        let src = entry.path();
        let dst = to.join(entry.file_name());
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            merge_into(&src, &dst)?;
            continue;
        }
        let newer = match (meta.modified().ok(), fs::metadata(&dst).and_then(|m| m.modified())) {
            (Some(a), Ok(b)) => a > b,
            _ => !dst.exists(),
        };
        if newer || !dst.exists() {
            let _ = fs::copy(&src, &dst);
        }
    }
    Ok(())
}

fn zip_tree(root: &Path, dest: &Path, prefix: &str) -> Result<(), String> {
    let file = fs::File::create(dest).map_err(|e| format!("could not create {}: {e}", dest.display()))?;
    let mut writer = zip::ZipWriter::new(file);
    let options: zip::write::SimpleFileOptions =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip_dir(&mut writer, root, prefix.trim_matches('/'), options)?;
    writer.finish().map_err(|e| format!("could not finish zip: {e}"))?;
    Ok(())
}

fn zip_dir<W: Write + std::io::Seek>(
    writer: &mut zip::ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    options: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("could not read {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = if prefix.is_empty() {
            entry.file_name().to_string_lossy().to_string()
        } else {
            format!("{prefix}/{}", entry.file_name().to_string_lossy())
        };
        if is_link(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            zip_dir(writer, &path, &name, options)?;
        } else {
            writer.start_file(name, options).map_err(|e| e.to_string())?;
            let mut file = fs::File::open(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, writer).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn extract_into(zip_path: &Path, root: &Path) -> Result<usize, String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("could not open {}: {e}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("not a zip archive: {e}"))?;
    let mut count = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(path) = entry.enclosed_name() else { continue };
        // Only accept a save-shaped archive: `saves/…`, `storage/…`, or plain
        // save files (an archive exported from a single build's folder).
        let text = path.to_string_lossy().replace('\\', "/");
        let looks_save = text.starts_with("saves/")
            || text.starts_with("storage/")
            || text.contains("/saves/")
            || !text.contains('/');
        if !looks_save {
            continue;
        }
        let target = root.join(&path);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        count += 1;
    }
    Ok(count)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::library::{Install, InstallKind, Layout, Library};
    use crate::platform::Os;
    use crate::state::{Accounts, Prefs};

    fn temp(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "llauncher-saves-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn fake_state(root: &Path) -> State {
        let portable = root.join("portable");
        let active = portable.join("data").join("data").join("GAME");
        fs::create_dir_all(active.join("saves").join("slot")).unwrap();
        fs::write(active.join("saves").join("slot").join("a.sav"), b"from larp").unwrap();
        fs::create_dir_all(active.join("storage")).unwrap();
        fs::write(active.join("storage").join("cloud.bin"), b"cloud").unwrap();

        let generic = root.join("generic");
        fs::create_dir_all(generic.join("local").join("data").join("GAME").join("saves").join("slot")).unwrap();
        fs::write(
            generic.join("local").join("data").join("GAME").join("saves").join("slot").join("b.sav"),
            b"from victory",
        )
        .unwrap();

        let mut prefs = Prefs::default();
        prefs.portable = true;
        prefs.portable_root = portable.display().to_string();
        State {
            root: root.join("larp"),
            os: Os::Linux,
            config_dir: root.join("config"),
            linux_env: root.join("config").join("linux.env"),
            prefs,
            prefs_path: root.join("config").join("launcher.json"),
            accounts: Accounts::default(),
            accounts_path: root.join("config").join("accounts.json"),
            accounts_root: root.join("accounts"),
            library: Library {
                installs: vec![Install {
                    id: "generic".into(),
                    source: String::new(),
                    name: "Generic".into(),
                    kind: InstallKind::Local,
                    path: generic,
                    layout: Layout::Script { script: "run.sh".into() },
                    added: 0,
                    command: String::new(),
                    env: String::new(),
                    version: String::new(),
                    isolation: Default::default(),
                    profile: None,
                    proton: String::new(),
                    wrapper: String::new(),
                    pre_launch: String::new(),
                    post_launch: String::new(),
                }],
                ..Default::default()
            },
            library_path: root.join("config").join("library.json"),
        }
    }

    #[test]
    fn shares_backs_up_exports_imports_and_unlinks() {
        let root = temp("flow");
        let state = fake_state(&root);
        let before = info(&state);
        assert_eq!(before.locations.len(), 2, "both builds are found");
        assert_eq!(before.save_files, 2);

        let (linked, skipped) = link_all(&state).unwrap();
        assert_eq!(linked, 2, "skipped: {skipped:?}");
        let vault = vault_saves(&state);
        assert!(vault.is_dir());
        assert!(vault.join("slot").join("a.sav").is_file());
        assert!(vault.join("slot").join("b.sav").is_file());
        assert!(root
            .join("portable/data/data/GAME/saves")
            .is_symlink());
        assert!(root
            .join("generic/local/data/GAME/saves")
            .is_symlink());
        assert!(discover(&state).iter().all(|l| l.linked));

        // Back up, change a file, restore it.
        let (zip, bytes) = backup(&state, "test").unwrap();
        assert!(zip.is_file() && bytes > 0);
        assert_eq!(list_backups(&state).len(), 1);
        fs::write(vault.join("slot").join("a.sav"), b"changed").unwrap();
        let restored = restore(&state, &zip).unwrap();
        assert!(restored >= 2);
        assert_eq!(
            fs::read(vault.join("slot").join("a.sav")).unwrap(),
            b"from larp"
        );

        // Export and import into a fresh vault.
        let export_path = root.join("export.zip");
        export(&state, &export_path).unwrap();
        fs::remove_dir_all(vault_dir(&state)).unwrap();
        let (count, safety) = import(&state, &export_path).unwrap();
        assert!(count >= 2);
        assert!(safety.is_none(), "no vault existed to protect");
        assert_eq!(
            fs::read(vault_saves(&state).join("slot").join("b.sav")).unwrap(),
            b"from victory"
        );

        // Unlink: the build gets a real folder with a copy again.
        let loc = discover(&state)
            .into_iter()
            .find(|l| l.label.contains("Generic"))
            .unwrap();
        unlink(&state, &loc).unwrap();
        assert!(!loc.saves.is_symlink());
        assert_eq!(
            fs::read(loc.saves.join("slot").join("b.sav")).unwrap(),
            b"from victory"
        );

        let _ = fs::remove_dir_all(root);
    }
}
