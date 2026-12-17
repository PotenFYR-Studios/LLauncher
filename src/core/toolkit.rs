//! Toolkit features: compatibility doctor, health scan, space optimizer,
//! portable bundles, mods, save sync, reports and benchmark advice.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::library::{self, Install, Source};
use crate::procs;
use crate::saves;
use crate::state::{Prefs, State};
use crate::util;

/// One line in a Toolkit card. `action` is (label, action, arg).
pub struct Item {
    pub title: String,
    pub chips: Vec<String>,
    pub text: String,
    pub action: Option<(&'static str, &'static str, String)>,
}

fn item(title: impl Into<String>, chip: impl Into<String>, text: impl Into<String>, action: Option<(&'static str, &'static str, String)>) -> Item {
    Item { title: title.into(), chips: vec![chip.into()], text: text.into(), action }
}

// ---------------------------------------------------------------------------
// 1. Crash doctor + 5. dependency doctor
// ---------------------------------------------------------------------------

/// What a failed launch most likely needs. Reads only the failure and log tail.
pub fn diagnose_crash(failure: Option<&str>, tail: &[String]) -> Vec<Item> {
    let Some(reason) = failure else {
        return vec![item("No failed launch", "idle", "Start the game; if it fails, the last session's output is diagnosed here.", None)];
    };
    let text = format!("{} {}", reason, tail.join("\n")).to_lowercase();
    let mut out = Vec::new();
    let probes: [(&str, &[&str], &str); 7] = [
        ("Vulkan / GPU driver", &["vk_error", "vulkan", "device lost", "device_lost", "d3d12", "dxgi_error"], "Update the GPU driver and try another Proton build (Compatibility tab)."),
        ("Missing runtime DLL", &["dll not found", "cannot find", "0xc0000135", "err:module", "msvcp", "vcruntime"], "Install the VC++ runtime or the launcher's Components; use a FULL package."),
        ("Proton / prefix", &["proton", "wine", "prefix", "umu-run"], "Try the other installed Proton build or reset the build's notes; a fresh prefix often fixes Wine errors."),
        ("Shader / cache", &["shader", "pipeline", "cache", "compiling"], "Clear the build's shader caches on Storage, then start once without changing settings."),
        ("Disk space", &["no space", "disk full", "enospc"], "Free space on the library drive and reinstall the package."),
        ("Permissions / files", &["permission denied", "access is denied", "read-only"], "Check the build folder is writable and not inside a read-only mount."),
        ("Checksum / bad package", &["checksum", "mismatch", "corrupt", "unexpected end"], "Reinstall the FULL package from Library → Sources; verify the digest."),
    ];
    let mut matched = false;
    for (title, keys, advice) in probes {
        if keys.iter().any(|k| text.contains(k)) {
            matched = true;
            out.push(item(title, "found", advice, Some(("Copy diagnostics", "log-bundle", String::new()))));
        }
    }
    if !matched {
        out.push(item("Unknown failure", "check log", format!("{reason}. Copy the log bundle and attach it to a build report."), Some(("Copy diagnostics", "log-bundle", String::new()))));
    }
    out.push(item("Fallback Proton", "try", "Switch this build to the next installed Proton build and start again.", Some(("Use next Proton", "compat-fallback-proton", String::new()))));
    out
}

/// Tools the launcher needs on this PC, with the copy-paste command to fix each.
pub fn dependencies(state: &State, hw: &crate::hardware::Hardware) -> Vec<Item> {
    let mut out = Vec::new();
    let umu = procs::which("umu-run").is_some();
    out.push(item(
        "umu-launcher",
        if umu { "ok" } else { "missing" },
        if umu { format!("Found {}", procs::which("umu-run").map(|p| p.display().to_string()).unwrap_or_default()) } else { "Needed for Windows builds on Linux. Install: sudo pacman -S umu-launcher".to_string() },
        None,
    ));
    match state.proton_path() {
        Some(p) => out.push(item("Proton", "ok", format!("Using {}", p.display()), None)),
        None => out.push(item("Proton", "missing", "No Proton found. Install GE-Proton or Proton-CachyOS through Steam, or set one in Compatibility.".to_string(), None)),
    }
    let seven = ["7z", "7zz", "7za", "bsdtar"].iter().find_map(|t| procs::which(t));
    out.push(item(
        "Archive extractor",
        if seven.is_some() { "ok" } else { "missing" },
        match seven {
            Some(t) => format!("{} handles 7z/tar packages", t.display()),
            None => "Zip packages work, other archives need 7-Zip or libarchive. Install: sudo pacman -S 7zip".into(),
        },
        None,
    ));
    let pwsh = cfg!(windows) || procs::which("pwsh").is_some();
    out.push(item(
        "PowerShell scripts",
        if pwsh { "ok" } else { "missing" },
        if pwsh { "Windows .ps1 builds can run".to_string() } else { "Only needed for builds whose start script is .ps1. Install: sudo pacman -S powershell".to_string() },
        None,
    ));
    out.push(item(
        "Vulkan",
        if hw.vulkan_ok { "ok" } else { "no GPU" },
        if hw.vulkan_ok { format!("{} graphics device(s) detected", hw.gpus.len()) } else { "No Vulkan-capable GPU report found.".into() },
        None,
    ));
    out.push(item(
        "git",
        if library::git_available() { "ok" } else { "missing" },
        if library::git_available() { "Cloning sources works".to_string() } else { "Needed to clone source builds. Install: sudo pacman -S git".to_string() },
        None,
    ));
    out
}

/// Installed Proton folders, best first.
pub fn proton_builds() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in crate::platform::proton_dirs() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() && e.file_name().to_string_lossy().to_lowercase().contains("proton") && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.sort_by_key(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        if n.contains("proton-ge") || n.contains("ge-proton") { 0 } else if n.contains("cachyos") { 1 } else if n.contains("experimental") { 2 } else { 3 }
    });
    out
}

/// The next Proton after the build's current one (used as crash fallback).
pub fn next_proton(current: &Path) -> Option<PathBuf> {
    let list = proton_builds();
    if list.is_empty() {
        return None;
    }
    let idx = list.iter().position(|p| same_dir(p, current)).unwrap_or(usize::MAX);
    Some(list[(idx + 1) % list.len()].clone())
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

// ---------------------------------------------------------------------------
// 6. Library health + 17. space optimizer
// ---------------------------------------------------------------------------

pub struct HealthFinding {
    pub title: String,
    pub level: &'static str,
    pub detail: String,
    pub action: Option<(&'static str, &'static str, String)>,
}

pub fn health(state: &State) -> Vec<HealthFinding> {
    let mut out = Vec::new();
    let mut paths: Vec<(PathBuf, String)> = Vec::new();
    for i in &state.library.installs {
        if !i.path.exists() {
            out.push(HealthFinding {
                title: format!("Missing folder: {}", i.name),
                level: "missing",
                detail: format!("{} no longer exists; forget this entry.", i.path.display()),
                action: Some(("Forget", "forget-install", i.id.clone())),
            });
            continue;
        }
        if let Ok(c) = fs::canonicalize(&i.path) {
            if let Some((_, other)) = paths.iter().find(|(p, _)| *p == c) {
                out.push(HealthFinding {
                    title: format!("Duplicate entry: {}", i.name),
                    level: "duplicate",
                    detail: format!("Points at the same folder as {other}. Remove one entry."),
                    action: Some(("Forget", "forget-install", i.id.clone())),
                });
            } else {
                paths.push((c, i.name.clone()));
            }
        }
        let target = match &i.layout {
            library::Layout::Script { script } => Some(i.path.join(script)),
            library::Layout::Exe { exe } => Some(i.path.join(exe)),
            library::Layout::Native { file } => Some(i.path.join(file)),
            library::Layout::Larp => Some(i.path.join("bin").join("larp.exe")),
            _ => None,
        };
        if let Some(t) = target
            && !t.exists() {
                out.push(HealthFinding {
                    title: format!("Start file missing: {}", i.name),
                    level: "broken",
                    detail: format!("{} does not exist; re-detect the layout or reinstall.", t.display()),
                    action: Some(("Re-detect layout", "health-fix", i.id.clone())),
                });
            }
        if matches!(i.layout, library::Layout::Unknown) {
            out.push(HealthFinding {
                title: format!("Unknown layout: {}", i.name),
                level: "broken",
                detail: "No program or start script was recognised. Set a start command under Launch settings, or re-detect after adding one.".into(),
                action: Some(("Re-detect layout", "health-fix", i.id.clone())),
            });
        }
        if matches!(i.layout, library::Layout::Source { .. }) && !matches!(i.kind, library::InstallKind::Local) {
            // Source builds are expected to need a build step, not an error.
        }
    }
    out
}

pub fn space_breakdown(state: &State) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = state
        .library
        .installs
        .iter()
        .map(|i| (i.name.clone(), util::dir_size(&i.path, 8)))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

/// Hard-link identical files across library builds. Returns (files, bytes freed).
pub fn dedupe(state: &State) -> Result<(u64, u64), String> {
    let mut files: Vec<PathBuf> = Vec::new();
    for i in &state.library.installs {
        collect_files(&i.path, 0, &mut files);
    }
    let mut seen: std::collections::HashMap<(u64, String), PathBuf> = std::collections::HashMap::new();
    let mut linked = 0;
    let mut saved = 0;
    for f in files {
        let Ok(meta) = fs::symlink_metadata(&f) else { continue };
        if meta.file_type().is_symlink() || !meta.is_file() || meta.len() < 4096 {
            continue;
        }
        let Ok(hash) = util::sha256_file(&f) else { continue };
        let key = (meta.len(), hash);
        if let Some(canon) = seen.get(&key) {
            let same_inode = match (fs::metadata(canon), fs::metadata(&f)) {
                (Ok(a), Ok(b)) => a.is_file() && same_inode_id(&a, &b),
                _ => false,
            };
            if same_inode || canon == &f {
                continue;
            }
            let temp = f.with_extension("llauncher-link-tmp");
            let _ = fs::remove_file(&temp);
            if fs::hard_link(canon, &temp).is_ok() {
                if fs::rename(&temp, &f).is_ok() {
                    linked += 1;
                    saved += meta.len();
                } else {
                    let _ = fs::remove_file(&temp);
                }
            }
        } else {
            seen.insert(key, f);
        }
    }
    Ok((linked, saved))
}

#[cfg(unix)]
fn same_inode_id(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
fn same_inode_id(a: &fs::Metadata, _b: &fs::Metadata) -> bool {
    let _ = a;
    false
}

fn collect_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let Ok(meta) = fs::symlink_metadata(&p) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files(&p, depth + 1, out);
        } else if meta.is_file() {
            out.push(p);
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Benchmark advice
// ---------------------------------------------------------------------------

/// Highest measured average fps build that still exists in the library.
pub fn bench_recommendation(state: &State) -> Option<(String, String)> {
    let mut best: Option<(&str, f32)> = None;
    for s in &state.prefs.sessions {
        if s.avg <= 0.0
            || s.exit != "ok"
            || s.secs < 15
            || !state.library.installs.iter().any(|i| i.id == s.build_id)
        {
            continue;
        }
        if best.map(|b| s.avg > b.1).unwrap_or(true) {
            best = Some((s.build_id.as_str(), s.avg));
        }
    }
    let (id, fps) = best?;
    let name = state.library.installs.iter().find(|i| i.id == id).map(|i| i.name.clone()).unwrap_or_else(|| id.to_string());
    let count = state
        .prefs
        .sessions
        .iter()
        .filter(|s| s.build_id == id && s.exit == "ok")
        .count();
    Some((id.to_string(), format!("{name} leads with {fps:.0} avg fps over {count} completed session(s). Set it active to use the settings it measured well with.")))
}

// ---------------------------------------------------------------------------
// 19. Settings migration
// ---------------------------------------------------------------------------

/// Copy the active build's settings.ini and launcher profile into another build.
pub fn migrate_settings(state: &mut State, target_id: &str) -> Result<String, String> {
    let Some(target) = state.library.installs.iter().find(|i| i.id == target_id).cloned() else {
        return Err("build not found".into());
    };
    if state.library.active.as_deref() == Some(target_id) {
        return Err("this is already the active build".into());
    }
    let mut copied = Vec::new();
    if let Some(src) = state.settings_ini() {
        let target_state = state.scoped_to(target_id).ok_or("build not found")?;
        let dest = target_state
            .settings_ini()
            .or_else(|| {
                let root = if target.isolation == library::Isolation::Separate {
                    state.build_data_dir(&target).join("data")
                } else {
                    state.base_data_dir().join("data")
                };
                Some(root.join("settings.ini"))
            })
            .ok_or("could not find a destination for settings.ini")?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if src != dest {
            fs::copy(&src, &dest).map_err(|e| format!("copy settings.ini: {e}"))?;
            copied.push("settings.ini".to_string());
        }
    }
    let overrides = state.prefs.overrides.clone();
    if let Some(t) = state.library.installs.iter_mut().find(|i| i.id == target_id) {
        t.profile = Some(overrides);
    }
    copied.push(format!("launcher profile ({} values)", state.prefs.overrides.len()));
    Ok(format!("Copied {} into {}.", copied.join(" + "), target.name))
}

// ---------------------------------------------------------------------------
// 15. Source build prerequisites
// ---------------------------------------------------------------------------

pub fn tool_hint(tool: &str) -> String {
    let windows = cfg!(windows);
    match tool {
        "git" if windows => "winget install Git.Git".into(),
        "git" => "sudo pacman -S git".into(),
        "cargo" if windows => "winget install Rustlang.Rustup".into(),
        "cargo" => "sudo pacman -S rustup && rustup default stable".into(),
        "cmake" if windows => "winget install Kitware.CMake".into(),
        "cmake" => "sudo pacman -S cmake".into(),
        "make" if windows => "install make (MSYS2 / ezwinports)".into(),
        "make" => "sudo pacman -S make".into(),
        "msbuild" if windows => "winget install Microsoft.VisualStudio.2022.BuildTools".into(),
        "msbuild" => "install .NET SDK / Mono build tools".into(),
        "meson" => if windows { "pip install meson".to_string() } else { "sudo pacman -S meson".into() },
        "ninja" if windows => "winget install Ninja-build.Ninja".into(),
        "ninja" => "sudo pacman -S ninja".into(),
        "go" if windows => "winget install GoLang.Go".into(),
        "go" => "sudo pacman -S go".into(),
        "dotnet" if windows => "winget install Microsoft.DotNet.SDK.8".into(),
        "dotnet" => "sudo pacman -S dotnet-sdk".into(),
        "npm" if windows => "winget install OpenJS.NodeJS.LTS".into(),
        "npm" => "sudo pacman -S npm".into(),
        "pnpm" if windows => "corepack enable pnpm".into(),
        "pnpm" => "sudo pacman -S pnpm".into(),
        "yarn" if windows => "corepack enable yarn".into(),
        "yarn" => "sudo pacman -S yarn".into(),
        "bun" if windows => "winget install Oven-sh.Bun".into(),
        "bun" => "curl -fsSL https://bun.sh/install | bash".into(),
        "powershell" if windows => "built in to Windows".into(),
        "powershell" => "sudo pacman -S powershell".into(),
        "bash" if windows => "install Git for Windows (includes Git Bash)".into(),
        "bash" => "sudo pacman -S bash".into(),
        "cmd" => "built in to Windows (not available on Linux; use a release/installer there)".into(),
        "7z" if windows => "winget install 7zip.7zip".into(),
        "7z" => "sudo pacman -S 7zip".into(),
        "innoextract" if windows => "install innoextract (MSYS2) for Inno Setup installers".into(),
        "innoextract" => "sudo pacman -S innoextract".into(),
        "msiextract" if windows => "install msitools (MSYS2) for MSI installers".into(),
        "msiextract" => "sudo pacman -S msitools".into(),
        other => format!("install {other}"),
    }
}

/// Tools a source build needs, with platform-specific install hints.
pub fn build_prereqs(install: &Install) -> Vec<(String, bool, String)> {
    let path = &install.path;
    let how = match &install.layout {
        crate::library::Layout::Source { build } => build.clone(),
        _ => library::source_build_marker(path).unwrap_or_default(),
    };
    let mut out: Vec<(String, bool, String)> = Vec::new();
    let mut need = |tool: &str, ok: bool| {
        if !out.iter().any(|(t, _, _)| t == tool) {
            out.push((tool.to_string(), ok, tool_hint(tool)));
        }
    };
    if how == "build.sh" || how == "install.sh" {
        need("bash", library::bash_available());
    } else if how == "build.ps1" {
        need("powershell", cfg!(windows) || procs::which("pwsh").is_some());
    } else if how == "build.bat" || how == "build.cmd" {
        need("cmd", cfg!(windows));
    } else if how == "cargo build --release" {
        need("cargo", procs::which("cargo").is_some());
    } else if how == "cmake" {
        need("cmake", procs::which("cmake").is_some());
        if cfg!(windows) {
            need("msbuild", procs::which("msbuild").is_some() || procs::which("cl").is_some() || procs::which("ninja").is_some());
        } else {
            need("make", procs::which("make").is_some() || procs::which("ninja").is_some());
        }
    } else if how == "meson" {
        need("meson", procs::which("meson").is_some());
        need("ninja", procs::which("ninja").is_some());
    } else if how == "go build" {
        need("go", procs::which("go").is_some());
    } else if how == "make" {
        need("make", procs::which("make").is_some());
    } else if how == "dotnet build" {
        need("dotnet", procs::which("dotnet").is_some());
    } else if !how.is_empty() && (how.contains(" && ") || how.starts_with("npm ") || how.starts_with("pnpm ") || how.starts_with("yarn ") || how.starts_with("bun ")) {
        let manager = how.split_whitespace().next().unwrap_or("npm");
        need(manager, procs::which(manager).is_some());
    }
    out
}

// ---------------------------------------------------------------------------
// 16. Portable setup bundle
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize)]
pub struct Bundle {
    pub version: u32,
    pub sources: Vec<Source>,
    pub installs: Vec<Install>,
    pub prefs: Prefs,
    pub settings_ini: Option<String>,
}

pub fn export_bundle(state: &State) -> Result<String, String> {
    let mut prefs = state.prefs.clone();
    prefs.github_token.clear();
    let b = Bundle {
        version: 1,
        sources: state.library.sources.clone(),
        installs: state.library.installs.clone(),
        prefs,
        settings_ini: state.settings_ini().and_then(|p| util::read_text(&p)),
    };
    serde_json::to_string_pretty(&b).map_err(|e| e.to_string())
}

pub fn import_bundle(state: &mut State, text: &str) -> Result<String, String> {
    let b: Bundle = serde_json::from_str(text).map_err(|e| format!("not a LLauncher bundle: {e}"))?;
    let mut sources_added = 0;
    for mut s in b.sources {
        if state.library.sources.iter().any(|x| x.repo.eq_ignore_ascii_case(&s.repo)) {
            continue;
        }
        if state.library.sources.iter().any(|x| x.id == s.id) {
            let mut n = 2;
            while state.library.sources.iter().any(|x| x.id == format!("{}-{n}", s.id)) {
                n += 1;
            }
            s.id = format!("{}-{n}", s.id);
        }
        s.origin = library::Origin::Custom;
        state.library.sources.push(s);
        sources_added += 1;
    }
    let mut updated = 0;
    for inc in b.installs {
        if let Some(existing) = state.library.installs.iter_mut().find(|i| i.id == inc.id) {
            existing.command = inc.command;
            existing.env = inc.env;
            existing.proton = inc.proton;
            existing.wrapper = inc.wrapper;
            existing.pre_launch = inc.pre_launch;
            existing.post_launch = inc.post_launch;
            existing.profile = inc.profile;
            existing.isolation = inc.isolation;
            updated += 1;
        } else if inc.path.exists() {
            let mut inc = inc;
            inc.layout = library::detect_layout(&inc.path);
            state.library.installs.push(inc);
            updated += 1;
        }
    }
    // Merge the launcher profile; keep this PC's paths, token and account.
    for (k, v) in &b.prefs.overrides {
        state.prefs.overrides.insert(k.clone(), v.clone());
    }
    let local = (state.prefs.game_exe.clone(), state.prefs.github_token.clone(), state.prefs.account.clone(), state.prefs.library_dir.clone(), state.prefs.portable, state.prefs.portable_root.clone());
    let overrides = state.prefs.overrides.clone();
    state.prefs = b.prefs;
    state.prefs.game_exe = local.0;
    state.prefs.github_token = local.1;
    state.prefs.account = local.2;
    state.prefs.library_dir = local.3;
    state.prefs.portable = local.4;
    state.prefs.portable_root = local.5;
    state.prefs.overrides = overrides;
    if let Some(cfg) = b.settings_ini {
        let dest = state.settings_ini().unwrap_or_else(|| state.data_dir().join("data").join("settings.ini"));
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        util::write_text(&dest, &cfg).map_err(|e| e.to_string())?;
    }
    state.save_library();
    state.save_prefs();
    Ok(format!("Bundle imported: {sources_added} source(s), {updated} installed build profile(s)."))
}

// ---------------------------------------------------------------------------
// 11. Save sync + snapshots
// ---------------------------------------------------------------------------

/// Copy save backup zips both ways with a folder (a synced/cloud folder).
/// Newer files win; nothing is deleted and no conflicting file is overwritten.
pub fn sync_saves(state: &State) -> Result<String, String> {
    let dir = state.prefs.save_sync_dir.trim();
    if dir.is_empty() {
        return Err("Choose a save sync folder first.".into());
    }
    let remote = util::expand_path(dir);
    fs::create_dir_all(&remote).map_err(|e| format!("could not create {}: {e}", remote.display()))?;
    let local = saves::backups_dir(state);
    fs::create_dir_all(&local).map_err(|e| e.to_string())?;
    let mut pushed = 0;
    let mut pulled = 0;
    let mut conflicts = 0;
    for src in [local.clone(), remote.clone()] {
        let dst = if src == local { remote.clone() } else { local.clone() };
        let Ok(entries) = fs::read_dir(&src) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("zip") {
                continue;
            }
            let name = e.file_name();
            let target = dst.join(&name);
            // Both copies exist: identical means already in sync; different
            // contents keep both — the newer replaces target and the older is
            // kept beside it as .conflict-<time>.zip.
            if target.is_file() {
                let same = match (util::sha256_file(&p), util::sha256_file(&target)) {
                    (Ok(a), Ok(b)) => a == b,
                    _ => false,
                };
                if same {
                    continue;
                }
                let src_newer = match (fs::metadata(&p).and_then(|m| m.modified()), fs::metadata(&target).and_then(|m| m.modified())) {
                    (Ok(a), Ok(b)) => a > b,
                    _ => true,
                };
                if !src_newer {
                    continue;
                }
                let stem = target.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "saves".into());
                let conflict = dst.join(format!("{stem}.conflict-{}.zip", util::now_secs()));
                if fs::copy(&target, &conflict).is_ok() {
                    conflicts += 1;
                }
            }
            if fs::copy(&p, &target).is_ok() {
                if src == local { pushed += 1 } else { pulled += 1 }
            }
        }
    }
    let snap = saves::backup(state, "snapshot").map(|_| 1).unwrap_or(0);
    Ok(format!("Save sync: {pushed} pushed, {pulled} pulled, {conflicts} conflict(s) preserved, {snap} new snapshot. Folder: {}", remote.display()))
}

// ---------------------------------------------------------------------------
// 14. Compatibility report
// ---------------------------------------------------------------------------

pub fn report_markdown(state: &State, hw: &crate::hardware::Hardware, failure: Option<&str>, tail: &[String]) -> String {
    let mut out = String::new();
    out.push_str("# LLauncher compatibility report\n\n");
    out.push_str(&format!("- Launcher: v{}\n", env!("CARGO_PKG_VERSION")));
    out.push_str(&format!("- OS: {:?}\n", state.os));
    out.push_str(&format!("- CPU: {}\n", hw.cpu));
    out.push_str(&format!("- RAM: {:.1} GB\n", hw.ram_gb));
    if let Some(g) = hw.primary_gpu() {
        out.push_str(&format!("- GPU: {} ({}, {})\n", g.name, g.vendor, g.driver));
    }
    if let Some(i) = state.library.active_install() {
        out.push_str(&format!("- Build: {} · {} · {}\n", i.name, i.version, i.layout.label()));
        out.push_str(&format!("- Asset: {}\n", match &i.kind {
            library::InstallKind::Release { asset, .. } => asset.clone(),
            _ => i.kind.label().to_string(),
        }));
        if !i.proton.is_empty() {
            out.push_str(&format!("- Proton override: {}\n", i.proton));
        }
    }
    if let Some(p) = state.proton_path() {
        out.push_str(&format!("- Proton: {}\n", p.file_name().unwrap_or_default().to_string_lossy()));
    }
    out.push_str(&format!("- Failure: {}\n", failure.unwrap_or("none (launch succeeded)")));
    out.push_str("\n## Last log lines\n\n```\n");
    for l in tail.iter().rev().take(60).collect::<Vec<_>>().into_iter().rev() {
        out.push_str(l);
        out.push('\n');
    }
    out.push_str("```\n");
    out
}

pub fn report_url(text: &str) -> String {
    let title = percent("Crash report from LLauncher");
    let body = percent(&text.chars().take(3000).collect::<String>());
    format!("https://github.com/PotenFYR-Studios/LLauncher/issues/new?title={title}&body={body}")
}

fn percent(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 12. Mod / patch manager
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize, Default)]
struct ModManifest {
    name: String,
    enabled: bool,
    hash: String,
    files: Vec<String>,
    #[serde(default)]
    backups: Vec<String>,
}

pub struct ModInfo {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub files: usize,
    pub hash: String,
    pub dir: PathBuf,
}

fn mods_root(state: &State) -> PathBuf {
    state.library_dir().parent().map(|p| p.join("mods")).unwrap_or_else(|| state.library_dir().join("mods"))
}

fn mod_dir(state: &State, install_id: &str, mod_id: &str) -> PathBuf {
    mods_root(state).join(install_id).join(mod_id)
}

fn read_manifest(dir: &Path) -> Option<ModManifest> {
    util::read_text(&dir.join("manifest.json")).and_then(|t| serde_json::from_str(&t).ok())
}

fn write_manifest(dir: &Path, m: &ModManifest) -> Result<(), String> {
    let text = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
    util::write_text(&dir.join("manifest.json"), &text).map_err(|e| e.to_string())
}

pub fn list_mods(state: &State, install_id: &str) -> Vec<ModInfo> {
    let root = mods_root(state).join(install_id);
    let Ok(entries) = fs::read_dir(&root) else { return Vec::new() };
    let mut out = Vec::new();
    for e in entries.flatten() {
        if !e.path().is_dir() {
            continue;
        }
        let Some(m) = read_manifest(&e.path()) else { continue };
        out.push(ModInfo {
            id: e.file_name().to_string_lossy().to_string(),
            name: m.name.clone(),
            enabled: m.enabled,
            files: m.files.len(),
            hash: m.hash.chars().take(12).collect(),
            dir: e.path(),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn copy_tree_files(from: &Path, to: &Path, base: &Path, list: &mut Vec<String>) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(from) else { return Ok(()) };
    for e in entries.flatten() {
        let p = e.path();
        let meta = fs::symlink_metadata(&p).map_err(|x| x.to_string())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let rel = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
        if meta.is_dir() {
            copy_tree_files(&p, to, base, list)?;
        } else if meta.is_file() {
            let target = to.join(&rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|x| x.to_string())?;
            }
            fs::copy(&p, &target).map_err(|x| x.to_string())?;
            list.push(rel);
        }
    }
    Ok(())
}

pub fn install_mod(state: &State, install_id: &str, source: &Path) -> Result<String, String> {
    let Some(install) = state.library.installs.iter().find(|i| i.id == install_id) else {
        return Err("build not found".into());
    };
    if !source.exists() {
        return Err(format!("{} not found", source.display()));
    }
    let name = source.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "mod".into());
    let id = library::slug(&name);
    let dir = mod_dir(state, install_id, &id);
    let _ = fs::remove_dir_all(&dir);
    let files_src = dir.join("files");
    fs::create_dir_all(&files_src).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    if source.is_dir() {
        copy_tree_files(source, &files_src, source, &mut files)?;
    } else {
        let extracted = dir.join("extracted");
        fs::create_dir_all(&extracted).map_err(|e| e.to_string())?;
        crate::components::extract_any(source, &extracted)?;
        copy_tree_files(&extracted, &files_src, &extracted, &mut files)?;
        let _ = fs::remove_dir_all(&extracted);
    }
    if files.is_empty() {
        let _ = fs::remove_dir_all(&dir);
        return Err("the mod folder has no files".into());
    }
    let mut hashes: Vec<String> = files
        .iter()
        .filter_map(|f| util::sha256_file(&files_src.join(f)).ok())
        .collect();
    hashes.sort();
    let hash = util::sha256_bytes(hashes.join(":").as_bytes());
    let manifest = ModManifest { name, enabled: false, hash, files, backups: Vec::new() };
    write_manifest(&dir, &manifest)?;
    let _ = install;
    Ok(format!("Added mod {} (disabled). Enable it from Toolkit → Mods.", manifest.name))
}

pub fn set_mod_enabled(state: &State, install_id: &str, mod_id: &str, enable: bool) -> Result<String, String> {
    let Some(install) = state.library.installs.iter().find(|i| i.id == install_id) else {
        return Err("build not found".into());
    };
    let dir = mod_dir(state, install_id, mod_id);
    let mut m = read_manifest(&dir).ok_or("mod not found")?;
    if m.enabled == enable {
        return Ok(format!("{} is already {}", m.name, if enable { "enabled" } else { "disabled" }));
    }
    let files_src = dir.join("files");
    if enable {
        for rel in &m.files {
            let src = files_src.join(rel);
            let dest = install.path.join(rel);
            if !src.is_file() {
                return Err(format!("mod file missing: {rel}"));
            }
            if dest.is_file() && !m.backups.contains(rel) {
                let bak = dir.join("backup").join(rel);
                if let Some(parent) = bak.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::copy(&dest, &bak).map_err(|e| e.to_string())?;
                m.backups.push(rel.clone());
            }
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::copy(&src, &dest).map_err(|e| e.to_string())?;
        }
        m.enabled = true;
    } else {
        for rel in &m.files {
            let dest = install.path.join(rel);
            let _ = fs::remove_file(&dest);
            let bak = dir.join("backup").join(rel);
            if bak.is_file() {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::copy(&bak, &dest).map_err(|e| e.to_string())?;
                let _ = fs::remove_file(&bak);
            }
        }
        m.backups.clear();
        m.enabled = false;
    }
    write_manifest(&dir, &m)?;
    Ok(format!("{} {}.", m.name, if enable { "enabled" } else { "disabled" }))
}

pub fn remove_mod(state: &State, install_id: &str, mod_id: &str) -> Result<String, String> {
    let dir = mod_dir(state, install_id, mod_id);
    let m = read_manifest(&dir).unwrap_or_default();
    if m.enabled {
        let Some(install) = state.library.installs.iter().find(|i| i.id == install_id) else {
            return Err("build not found".into());
        };
        for rel in &m.files {
            let dest = install.path.join(rel);
            let _ = fs::remove_file(&dest);
            let bak = dir.join("backup").join(rel);
            if bak.is_file() {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent).ok();
                }
                let _ = fs::copy(&bak, &dest);
            }
        }
    }
    fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(format!("Removed mod {}.", m.name))
}

// Convenience for a report written next to the launcher's data.
pub fn save_report(state: &State, text: &str) -> Result<PathBuf, String> {
    let dir = state.base_data_dir().join("reports");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("report-{}.md", util::now_secs()));
    util::write_text(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Merge a bundle's saved overrides with the active profile; kept for tests.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_doctor_finds_known_signatures() {
        let tail = vec!["wine: Unhandled page fault on read access".to_string(), "vkQueueSubmit: VK_ERROR_DEVICE_LOST".to_string()];
        let rows = diagnose_crash(Some("exit code 1"), &tail);
        assert!(rows.iter().any(|i| i.title.contains("Vulkan")));
        assert!(rows.iter().any(|i| i.action.is_some()));
    }

    #[test]
    fn dedupe_hardlinks_identical_files() {
        let base = std::env::temp_dir().join(format!("llauncher-dedupe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let a = base.join("a");
        let b = base.join("b");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let payload: Vec<u8> = (0..8192).map(|i| (i % 251) as u8).collect();
        fs::write(a.join("same.bin"), &payload).unwrap();
        fs::write(b.join("same.bin"), &payload).unwrap();
        let mut st = crate::state::State {
            root: base.clone(),
            os: crate::platform::Os::detect(),
            config_dir: base.clone(),
            linux_env: base.join("linux.env"),
            prefs: Default::default(),
            prefs_path: base.join("launcher.json"),
            accounts: Default::default(),
            accounts_path: base.join("accounts.json"),
            accounts_root: base.clone(),
            library: Default::default(),
            library_path: base.join("library.json"),
        };
        st.prefs.library_dir = base.display().to_string();
        for (id, path) in [("a", a.clone()), ("b", b.clone())] {
            st.library.installs.push(Install {
                id: id.into(),
                source: String::new(),
                name: id.into(),
                kind: library::InstallKind::Local,
                path,
                layout: library::Layout::Unknown,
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
            });
        }
        let (files, saved) = dedupe(&st).unwrap();
        assert_eq!(files, 1);
        assert!(saved >= 8192);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn bundle_roundtrip_and_report_escape() {
        let base = std::env::temp_dir().join(format!("llauncher-bundle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let mut st = crate::state::State {
            root: base.clone(),
            os: crate::platform::Os::detect(),
            config_dir: base.clone(),
            linux_env: base.join("linux.env"),
            prefs: Default::default(),
            prefs_path: base.join("launcher.json"),
            accounts: Default::default(),
            accounts_path: base.join("accounts.json"),
            accounts_root: base.clone(),
            library: Default::default(),
            library_path: base.join("library.json"),
        };
        st.prefs.overrides.insert("LARP_UPSCALER".into(), "fsr".into());
        st.prefs.github_token = "secret".into();
        st.library.sources.push(Source {
            id: "s".into(),
            name: "s".into(),
            repo: "a/b".into(),
            branch: String::new(),
            origin: library::Origin::Custom,
            note: String::new(),
            added: 0,
            channel: "all".into(),
            auto_download: false,
        });
        let text = export_bundle(&st).unwrap();
        assert!(!text.contains("secret"), "token must not be exported");
        st.library.sources.clear();
        st.prefs.overrides.clear();
        import_bundle(&mut st, &text).unwrap();
        assert_eq!(st.library.sources.len(), 1);
        assert_eq!(st.prefs.overrides.get("LARP_UPSCALER").map(String::as_str), Some("fsr"));
        assert!(report_url("a b").contains("a%20b"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn mods_overlay_and_restore_with_backup() {
        let base = std::env::temp_dir().join(format!("llauncher-mod-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let build = base.join("build");
        let source = base.join("modsrc");
        fs::create_dir_all(&build).unwrap();
        fs::create_dir_all(&source).unwrap();
        fs::write(build.join("overlay.txt"), "original").unwrap();
        fs::write(source.join("overlay.txt"), "patched").unwrap();
        let mut st = crate::state::State {
            root: build.clone(),
            os: crate::platform::Os::detect(),
            config_dir: base.clone(),
            linux_env: base.join("linux.env"),
            prefs: Default::default(),
            prefs_path: base.join("launcher.json"),
            accounts: Default::default(),
            accounts_path: base.join("accounts.json"),
            accounts_root: base.clone(),
            library: Default::default(),
            library_path: base.join("library.json"),
        };
        st.prefs.library_dir = base.join("lib").display().to_string();
        st.library.installs.push(Install {
            id: "b1".into(),
            source: String::new(),
            name: "build".into(),
            kind: library::InstallKind::Local,
            path: build.clone(),
            layout: library::Layout::Unknown,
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
        });
        let msg = install_mod(&st, "b1", &source).unwrap();
        assert!(msg.contains("disabled"));
        let mods = list_mods(&st, "b1");
        assert_eq!(mods.len(), 1);
        set_mod_enabled(&st, "b1", &mods[0].id, true).unwrap();
        assert_eq!(fs::read_to_string(build.join("overlay.txt")).unwrap(), "patched");
        set_mod_enabled(&st, "b1", &mods[0].id, false).unwrap();
        assert_eq!(fs::read_to_string(build.join("overlay.txt")).unwrap(), "original");
        remove_mod(&st, "b1", &mods[0].id).unwrap();
        assert!(list_mods(&st, "b1").is_empty());
        let _ = fs::remove_dir_all(&base);
    }
}
