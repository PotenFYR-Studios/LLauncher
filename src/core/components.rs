//! Optional upscalers, generators and mods: detection, one-click install
//! (download or copy from a copy already on this PC), activation and cleanup.
//!
//! Every file the launcher adds is recorded in `components.json` in the config
//! folder, so "Remove" deletes exactly what was added and nothing else.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::procs::TaskMsg;
use crate::util;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// Fixed files from fixed URLs (optional SHA-256).
    Direct(&'static [(&'static str, &'static str, Option<&'static str>)]),
    /// The latest GitHub release's zip; only `pick` files are taken.
    GithubZip { repo: &'static str, starts: &'static str, ends: &'static str, excludes: &'static [&'static str], pick: &'static [&'static str], under: &'static str },
    /// The latest GitHub release's archive (7z/zip); everything useful is taken.
    GithubArchive { repo: &'static str },
    /// Not redistributable from a stable URL: found on this PC or imported.
    Manual,
    /// Part of the layer's own larp.exe (MVFG): present whenever the build
    /// has it, updated with the build, never downloaded on its own.
    BuiltIn { marker: &'static str },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need {
    /// Worth having on every machine.
    Recommended,
    /// Recommended when the render GPU is NVIDIA.
    Nvidia,
    /// Only for people who want it.
    Optional,
}

pub struct Def {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub blurb: &'static str,
    /// Folder relative to the program root.
    pub dir: &'static str,
    pub required: &'static [&'static str],
    pub extra: &'static [&'static str],
    pub need: Need,
    pub source: Source,
    /// Lower-case file names that identify this component during a scan.
    pub scan: &'static [&'static str],
    /// The whole folder is the component (DittoSR).
    pub whole_dir: bool,
    /// Upscaler value this component enables, if any.
    pub upscaler: Option<&'static str>,
}

pub const DEFS: &[Def] = &[
    Def {
        id: "mvfg",
        name: "MVFG (multi-frame generation)",
        icon: crate::core::icon::ROCKET_LAUNCH,
        blurb: "The layer's own frame generator: up to 6x on any GPU, with any upscaler. Built into larp.exe, so it comes and updates with the build.",
        dir: "bin",
        required: &["larp.exe"],
        extra: &[],
        need: Need::Recommended,
        source: Source::BuiltIn { marker: "mvfg" },
        scan: &[],
        whole_dir: false,
        upscaler: None,
    },
    Def {
        id: "fsr",
        name: "AMD FidelityFX (FSR 4 / 3.1)",
        icon: crate::core::icon::TRIANGLE,
        blurb: "Upscaling and frame generation on every GPU; FSR 4 on RDNA 4. AMD's signed SDK 2.4.0 DLLs, SHA-256 checked.",
        dir: "bin/fsr",
        required: &["amd_fidelityfx_loader_dx12.dll", "amd_fidelityfx_upscaler_dx12.dll"],
        extra: &["amd_fidelityfx_framegeneration_dx12.dll"],
        need: Need::Recommended,
        source: Source::Direct(&[
            ("amd_fidelityfx_loader_dx12.dll", concat!("https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin", "/amd_fidelityfx_loader_dx12.dll"), Some("e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb")),
            ("amd_fidelityfx_upscaler_dx12.dll", concat!("https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin", "/amd_fidelityfx_upscaler_dx12.dll"), Some("aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace")),
            ("amd_fidelityfx_framegeneration_dx12.dll", concat!("https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin", "/amd_fidelityfx_framegeneration_dx12.dll"), Some("e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6")),
        ]),
        scan: &[],
        whole_dir: false,
        upscaler: Some("fsr"),
    },
    Def {
        id: "dlss",
        name: "NVIDIA DLSS (SR, FG, RR)",
        icon: crate::core::icon::EYE,
        blurb: "DLSS Super Resolution, Frame Generation and Ray Reconstruction from NVIDIA's public DLSS SDK. RTX cards only.",
        dir: "bin/dlss",
        required: &["nvngx_dlss.dll"],
        extra: &["nvngx_dlssg.dll", "nvngx_dlssd.dll"],
        need: Need::Nvidia,
        source: Source::Direct(&[
            ("nvngx_dlss.dll", concat!("https://raw.githubusercontent.com/NVIDIA/DLSS/main/lib/Windows_x86_64/rel", "/nvngx_dlss.dll"), None),
            ("nvngx_dlssg.dll", concat!("https://raw.githubusercontent.com/NVIDIA/DLSS/main/lib/Windows_x86_64/rel", "/nvngx_dlssg.dll"), None),
            ("nvngx_dlssd.dll", concat!("https://raw.githubusercontent.com/NVIDIA/DLSS/main/lib/Windows_x86_64/rel", "/nvngx_dlssd.dll"), None),
        ]),
        scan: &["nvngx_dlss.dll", "nvngx_dlssg.dll", "nvngx_dlssd.dll"],
        whole_dir: false,
        upscaler: Some("dlss"),
    },
    Def {
        id: "streamline",
        name: "NVIDIA Streamline",
        icon: crate::core::icon::WAVE_SINE,
        blurb: "Frame-pacing backend for DLSS frame generation, the MFG unlocker and OptiScaler. Production DLLs from the latest SDK.",
        dir: "bin/streamline",
        required: &["sl.interposer.dll", "sl.common.dll"],
        extra: &["sl.dlss_g.dll", "sl.reflex.dll", "sl.pcl.dll", "sl.dlss.dll"],
        need: Need::Nvidia,
        source: Source::GithubZip {
            repo: "NVIDIA-RTX/Streamline",
            starts: "streamline-sdk-v",
            ends: ".zip",
            excludes: &["aarch64", "arm64"],
            pick: &["sl.interposer.dll", "sl.common.dll", "sl.dlss_g.dll", "sl.reflex.dll", "sl.pcl.dll", "sl.dlss.dll"],
            under: "bin/x64",
        },
        scan: &["sl.interposer.dll"],
        whole_dir: false,
        upscaler: None,
    },
    Def {
        id: "sdl3",
        name: "SDL3 gamepads",
        icon: crate::core::icon::GAME_CONTROLLER,
        blurb: "Lets the layer read DualSense / DualShock pads directly: rumble, gyro and the right button prompts.",
        dir: "bin",
        required: &["SDL3.dll"],
        extra: &[],
        need: Need::Recommended,
        source: Source::GithubZip {
            repo: "libsdl-org/SDL",
            starts: "SDL3-",
            ends: "-win32-x64.zip",
            excludes: &["devel"],
            pick: &["SDL3.dll"],
            under: "",
        },
        scan: &["sdl3.dll"],
        whole_dir: false,
        upscaler: None,
    },
    Def {
        id: "optiscaler",
        name: "OptiScaler",
        icon: crate::core::icon::FLASK,
        blurb: "Third-party upscaler switcher (XeSS, FSR, DLSS inputs/outputs). Advanced: it can override DLSS presets. Insert opens its menu.",
        dir: "bin",
        required: &["OptiScaler.dll"],
        extra: &["OptiScaler.ini"],
        need: Need::Optional,
        source: Source::GithubArchive { repo: "optiscaler/OptiScaler" },
        scan: &[],
        whole_dir: false,
        upscaler: None,
    },
    Def {
        id: "dittosr",
        name: "DittoSR",
        icon: crate::core::icon::CIRCLE_HALF,
        blurb: "Alternative upscaler and generator with its own dittosr.ini. Not published on a stable URL: found on this PC or imported.",
        dir: "bin/dittosr",
        required: &[],
        extra: &[],
        need: Need::Optional,
        source: Source::Manual,
        scan: &["dittosr.ini"],
        whole_dir: true,
        upscaler: Some("dittosr"),
    },
    Def {
        id: "mfg",
        name: "MFG Unlocker (external)",
        icon: crate::core::icon::ROCKET_LAUNCH,
        blurb: "External mfg\\winmm.dll for RTX 20/30 multi-frame generation. RTX 40/50 use the layer's built-in unlocker.",
        dir: "bin/mfg",
        required: &["winmm.dll"],
        extra: &[],
        need: Need::Optional,
        source: Source::Manual,
        scan: &["winmm.dll"],
        whole_dir: false,
        upscaler: None,
    },
];

pub fn def(id: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.id == id)
}

// ---------------------------------------------------------------------------
// Manifest
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Record {
    pub files: Vec<String>,
    pub source: String,
    pub version: String,
    pub at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub installed: HashMap<String, Record>,
}

impl Manifest {
    pub fn load(path: &Path) -> Self {
        util::read_text(path).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        util::write_text(path, &text).map_err(|e| e.to_string())
    }
}

// ---------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Package,
    Launcher,
    DataFolder,
}

#[derive(Clone, Debug)]
pub struct Status {
    pub id: &'static str,
    pub present: bool,
    pub origin: Option<Origin>,
    pub location: Option<PathBuf>,
    pub version: Option<String>,
    pub files: Vec<(String, u64)>,
    pub bytes: u64,
    pub partial: bool,
}

/// Where the layer would find each component, in its own search order.
fn locations(def: &Def, root: &Path, data: &Path) -> Vec<(PathBuf, Origin)> {
    let mut out = vec![(root.join(def.dir), Origin::Package)];
    match def.id {
        "fsr" => out.push((data.join("fsr"), Origin::DataFolder)),
        "dlss" => out.push((data.join("dlss"), Origin::DataFolder)),
        _ => {}
    }
    out
}

pub fn status(root: &Path, data: &Path, manifest: &Manifest) -> Vec<Status> {
    DEFS.iter().map(|d| status_one(d, root, data, manifest)).collect()
}

/// Does this file contain `marker` (case-insensitive ASCII)? Cached by
/// (path, size, mtime): larp.exe is ~20 MB and the status runs often.
fn file_mentions(path: &Path, marker: &str) -> bool {
    type Key = (PathBuf, u64, u64, String);
    static CACHE: OnceLock<Mutex<HashMap<Key, bool>>> = OnceLock::new();
    let Ok(meta) = fs::metadata(path) else { return false };
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let key = (path.to_path_buf(), meta.len(), mtime, marker.to_string());
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&key).copied()) {
        return hit;
    }
    let needle = marker.to_ascii_lowercase().into_bytes();
    let found = fs::read(path)
        .map(|data| !needle.is_empty() && data.windows(needle.len()).any(|w| w.eq_ignore_ascii_case(&needle)))
        .unwrap_or(false);
    if let Ok(mut c) = cache.lock() {
        c.insert(key, found);
    }
    found
}

fn status_one(def: &'static Def, root: &Path, data: &Path, manifest: &Manifest) -> Status {
    if let Source::BuiltIn { marker } = def.source {
        let exe = root.join(def.dir).join(def.required.first().copied().unwrap_or("larp.exe"));
        let present = file_mentions(&exe, marker);
        let bytes = if present { fs::metadata(&exe).map(|m| m.len()).unwrap_or(0) } else { 0 };
        return Status {
            id: def.id,
            present,
            origin: present.then_some(Origin::Package),
            location: present.then(|| root.join(def.dir)),
            version: None,
            files: if present { vec![(exe.file_name().unwrap_or_default().to_string_lossy().to_string(), bytes)] } else { Vec::new() },
            bytes,
            partial: false,
        };
    }
    let record = manifest.installed.get(def.id);
    for (dir, origin) in locations(def, root, data) {
        let present = if def.whole_dir {
            dir.is_dir() && fs::read_dir(&dir).map(|mut e| e.next().is_some()).unwrap_or(false)
        } else {
            def.required.iter().all(|f| dir.join(f).exists())
        };
        let any = def.required.iter().chain(def.extra).any(|f| dir.join(f).exists());
        // A dedicated folder with some of the files counts as a partial install.
        if !present && !(any && def.dir != "bin") {
            continue;
        }
        let mut files = Vec::new();
        let mut bytes = 0;
        if def.whole_dir {
            bytes = util::dir_size(&dir, 6);
            files.push((def.dir.to_string(), bytes));
        } else {
            for f in def.required.iter().chain(def.extra) {
                let p = dir.join(f);
                if let Ok(meta) = fs::metadata(&p) {
                    files.push((f.to_string(), meta.len()));
                    bytes += meta.len();
                }
            }
        }
        let version = def
            .required
            .first()
            .and_then(|f| pe_version_cached(&dir.join(f)))
            .or_else(|| record.map(|r| r.version.clone()).filter(|v| !v.is_empty()));
        let origin = if origin == Origin::Package && record.is_some() { Origin::Launcher } else { origin };
        return Status {
            id: def.id,
            present,
            origin: Some(origin),
            location: Some(dir),
            version,
            files,
            bytes,
            partial: !present,
        };
    }
    Status { id: def.id, present: false, origin: None, location: None, version: None, files: Vec::new(), bytes: 0, partial: false }
}

// ---------------------------------------------------------------------------
// PE helpers: architecture and file version, cached by (path, size, mtime)
// ---------------------------------------------------------------------------

type VerKey = (PathBuf, u64, u64);

fn ver_cache() -> &'static Mutex<HashMap<VerKey, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<VerKey, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn pe_version_cached(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let key = (path.to_path_buf(), meta.len(), mtime);
    if let Some(v) = ver_cache().lock().ok()?.get(&key) {
        return v.clone();
    }
    let v = pe_version(path).map(|v| format!("{}.{}.{}.{}", v.0, v.1, v.2, v.3));
    if let Ok(mut cache) = ver_cache().lock() {
        cache.insert(key, v.clone());
    }
    v
}

/// VS_FIXEDFILEINFO file version.
pub fn pe_version(path: &Path) -> Option<(u16, u16, u16, u16)> {
    let mut data = Vec::new();
    fs::File::open(path).ok()?.read_to_end(&mut data).ok()?;
    const SIG: [u8; 4] = [0xBD, 0x04, 0xEF, 0xFE];
    // Resources live near the end; search backwards first.
    let pos = data.windows(4).rposition(|w| w == SIG)?;
    let rd = |o: usize| -> Option<u32> { data.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) };
    let ms = rd(pos + 8)?;
    let ls = rd(pos + 12)?;
    Some(((ms >> 16) as u16, (ms & 0xffff) as u16, (ls >> 16) as u16, (ls & 0xffff) as u16))
}

/// true for a 64-bit x86 PE (what larp.exe loads).
pub fn is_pe_x64(path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else { return false };
    let mut head = vec![0u8; 4096];
    let Ok(n) = f.read(&mut head) else { return false };
    if n < 0x40 || &head[..2] != b"MZ" {
        return false;
    }
    let off = u32::from_le_bytes([head[0x3c], head[0x3d], head[0x3e], head[0x3f]]) as usize;
    if off + 6 > n || &head[off..off + 4] != b"PE\0\0" {
        return false;
    }
    u16::from_le_bytes([head[off + 4], head[off + 5]]) == 0x8664
}

fn version_tuple(v: &Option<String>) -> Vec<u32> {
    v.as_deref().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

// ---------------------------------------------------------------------------
// Scan: find copies already on this PC
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Found {
    pub id: &'static str,
    /// File (or folder for whole-dir components).
    pub path: PathBuf,
    pub version: Option<String>,
    pub size: u64,
    pub modified: u64,
}

pub fn scan_roots(game_exe: Option<&Path>, root: &Path) -> Vec<PathBuf> {
    let home = util::home_dir();
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut steam_libs = Vec::new();
    if cfg!(windows) {
        for base in ["C:\\Program Files (x86)\\Steam", "C:\\Program Files\\Steam"] {
            steam_libs.push(PathBuf::from(base));
        }
        roots.push(PathBuf::from("C:\\Program Files\\Epic Games"));
        roots.push(PathBuf::from("C:\\XboxGames"));
        roots.push(PathBuf::from("C:\\Program Files (x86)\\GOG Galaxy\\Games"));
        roots.push(home.join("Games"));
    } else {
        for base in [
            home.join(".local/share/Steam"),
            home.join(".steam/steam"),
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        ] {
            steam_libs.push(base);
        }
        roots.push(home.join("Games"));
        roots.push(home.join("games"));
        for d in ["/usr/lib/nvidia/wine", "/usr/lib64/nvidia/wine", "/usr/lib/x86_64-linux-gnu/nvidia/wine", "/usr/lib/x86_64-linux-gnu/nvidia/current/wine"] {
            roots.push(PathBuf::from(d));
        }
    }
    for base in steam_libs {
        let vdf = base.join("steamapps").join("libraryfolders.vdf");
        roots.push(base.join("steamapps").join("common"));
        if let Some(text) = util::read_text(&vdf) {
            for line in text.lines() {
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("\"path\"") {
                    let p = rest.trim().trim_matches('"').replace("\\\\", "\\");
                    roots.push(PathBuf::from(p).join("steamapps").join("common"));
                }
            }
        }
    }
    if let Some(game) = game_exe
        && let Some(dir) = game.parent().and_then(Path::parent) {
            roots.push(dir.to_path_buf());
        }
    if let Some(parent) = root.parent() {
        roots.push(parent.to_path_buf());
    }
    let mut seen = std::collections::HashSet::new();
    roots.retain(|r| r.is_dir() && seen.insert(fs::canonicalize(r).unwrap_or_else(|_| r.clone())));
    roots
}

pub fn scan(roots: &[PathBuf], exclude: &Path, cancel: &AtomicBool, mut on_dir: impl FnMut(usize)) -> Vec<Found> {
    let mut wanted: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
    for d in DEFS {
        for name in d.scan {
            wanted.entry(*name).or_default().push(d.id);
        }
    }
    let exclude = fs::canonicalize(exclude).unwrap_or_else(|_| exclude.to_path_buf());
    let mut hits: Vec<(&'static str, PathBuf)> = Vec::new();
    let mut visited = 0usize;
    const SKIP: &[&str] = &["pfx", "compatdata", "shadercache", ".git", "node_modules", "proc", "temp", "steamworks shared"];

    fn walk(
        dir: &Path,
        depth: usize,
        wanted: &HashMap<&'static str, Vec<&'static str>>,
        exclude: &Path,
        hits: &mut Vec<(&'static str, PathBuf)>,
        visited: &mut usize,
        cancel: &AtomicBool,
        on_dir: &mut dyn FnMut(usize),
    ) {
        if depth > 7 || *visited > 400_000 || cancel.load(Ordering::Relaxed) {
            return;
        }
        if dir.starts_with(exclude) {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else { return };
        *visited += 1;
        if (*visited).is_multiple_of(200) {
            on_dir(*visited);
        }
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if ft.is_dir() {
                if SKIP.contains(&name.as_str()) {
                    continue;
                }
                walk(&entry.path(), depth + 1, wanted, exclude, hits, visited, cancel, on_dir);
            } else if let Some(ids) = wanted.get(name.as_str()) {
                for id in ids {
                    hits.push((id, entry.path()));
                }
            }
        }
    }
    for root in roots {
        walk(root, 0, &wanted, &exclude, &mut hits, &mut visited, cancel, &mut on_dir);
    }

    let mut out = Vec::new();
    for (id, path) in hits {
        let parent_name = path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let (target, ok) = match id {
            "dittosr" => {
                let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
                (dir, parent_name.contains("ditto"))
            }
            "mfg" => (path.clone(), parent_name == "mfg" && is_pe_x64(&path)),
            "streamline" => {
                let ok = path.parent().map(|p| p.join("sl.common.dll").is_file()).unwrap_or(false) && is_pe_x64(&path);
                (path.clone(), ok)
            }
            _ => (path.clone(), is_pe_x64(&path)),
        };
        if !ok {
            continue;
        }
        let meta = fs::metadata(&path).ok();
        let size = if id == "dittosr" { util::dir_size(&target, 4) } else { meta.as_ref().map(|m| m.len()).unwrap_or(0) };
        let modified = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let version = if id == "dittosr" { None } else { pe_version_cached(&path) };
        out.push(Found { id, path: target, version, size, modified });
    }
    // Best first: highest file version, then newest.
    out.sort_by(|a, b| {
        version_tuple(&b.version)
            .cmp(&version_tuple(&a.version))
            .then(b.modified.cmp(&a.modified))
    });
    out
}

/// The best copy found for one component file name (e.g. nvngx_dlssg.dll).
pub fn best_for<'a>(found: &'a [Found], id: &str, file: &str) -> Option<&'a Found> {
    found
        .iter()
        .filter(|f| f.id == id)
        .filter(|f| f.path.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(file)).unwrap_or(file.is_empty()))
        .max_by(|a, b| version_tuple(&a.version).cmp(&version_tuple(&b.version)).then(a.modified.cmp(&b.modified)))
}

// ---------------------------------------------------------------------------
// Install / import / remove
// ---------------------------------------------------------------------------

pub struct Ctx {
    pub root: PathBuf,
    pub cache: PathBuf,
    pub manifest_path: PathBuf,
    pub tx: Sender<TaskMsg>,
    pub cancel: Arc<AtomicBool>,
}

impl Ctx {
    fn log(&self, text: impl Into<String>) {
        let _ = self.tx.send(TaskMsg::Log(text.into()));
    }
    fn progress(&self, f: f32, stage: impl Into<String>) {
        let _ = self.tx.send(TaskMsg::Progress(f, stage.into()));
    }
}

fn record(ctx: &Ctx, id: &str, files: Vec<String>, source: &str, version: String) -> Result<(), String> {
    let mut m = Manifest::load(&ctx.manifest_path);
    let entry = m.installed.entry(id.to_string()).or_default();
    for f in files {
        if !entry.files.contains(&f) {
            entry.files.push(f);
        }
    }
    entry.source = source.to_string();
    if !version.is_empty() {
        entry.version = version;
    }
    entry.at = util::now_secs();
    m.save(&ctx.manifest_path)
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn copy_atomic(from: &Path, to: &Path) -> Result<u64, String> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = to.with_extension("launcher-tmp");
    let n = fs::copy(from, &tmp).map_err(|e| format!("copy {}: {e}", from.display()))?;
    fs::rename(&tmp, to).map_err(|e| e.to_string())?;
    Ok(n)
}

/// Download and install from the component's own source.
pub fn download_install(def: &'static Def, ctx: &Ctx, weight: (f32, f32)) -> Result<String, String> {
    let (base, span) = weight;
    let dir = ctx.root.join(def.dir);
    let work = ctx.cache.join("components").join(def.id);
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    match def.source {
        Source::Direct(files) => {
            let mut written = Vec::new();
            for (i, (name, url, sha)) in files.iter().enumerate() {
                let part = work.join(name);
                ctx.log(format!("{}: downloading {name}", def.name));
                let n = files.len() as f32;
                crate::builds::download_cancellable(url, &part, Some(&ctx.cancel), |p| {
                    ctx.progress(base + span * ((i as f32 + p.fraction) / n), format!("{} {}", def.name, p.stage));
                })?;
                if !is_pe_x64(&part) {
                    return Err(format!("{name}: the server did not return a DLL"));
                }
                if let Some(expected) = sha {
                    let actual = util::sha256_file(&part).map_err(|e| e.to_string())?;
                    if !actual.eq_ignore_ascii_case(expected) {
                        return Err(format!("{name}: SHA-256 mismatch (expected {expected}, got {actual})"));
                    }
                    ctx.log(format!("{name}: SHA-256 verified"));
                }
                let target = dir.join(name);
                copy_atomic(&part, &target)?;
                let _ = fs::remove_file(&part);
                written.push(rel(&ctx.root, &target));
            }
            let version = def.required.first().and_then(|f| pe_version_cached(&dir.join(f))).unwrap_or_default();
            record(ctx, def.id, written, "download", version.clone())?;
            Ok(format!("{} installed{}", def.name, if version.is_empty() { String::new() } else { format!(" ({version})") }))
        }
        Source::GithubZip { repo, starts, ends, excludes, pick, under } => {
            ctx.log(format!("{}: reading the latest {repo} release", def.name));
            let release = crate::builds::fetch_latest(repo)?;
            let asset = release
                .assets
                .iter()
                .find(|a| a.name.starts_with(starts) && a.name.ends_with(ends) && !excludes.iter().any(|x| a.name.contains(x)))
                .ok_or_else(|| format!("{repo} {}: no matching package", release.tag_name))?;
            let zip_path = work.join(&asset.name);
            ctx.log(format!("{}: downloading {} ({})", def.name, asset.name, util::human_bytes(asset.size)));
            crate::builds::download_cancellable(&asset.browser_download_url, &zip_path, Some(&ctx.cancel), |p| {
                ctx.progress(base + span * 0.9 * p.fraction, format!("{} {}", def.name, p.stage));
            })?;
            let file = fs::File::open(&zip_path).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("opening {}: {e}", asset.name))?;
            let mut written = Vec::new();
            for want in pick.iter() {
                let mut chosen: Option<usize> = None;
                for i in 0..archive.len() {
                    let entry = archive.by_index(i).map_err(|e| e.to_string())?;
                    let Some(path) = entry.enclosed_name() else { continue };
                    let text = path.to_string_lossy().replace('\\', "/");
                    let lower = text.to_lowercase();
                    let file_ok = lower.rsplit('/').next() == Some(&want.to_lowercase());
                    let parent = lower.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                    let under_ok = under.is_empty() || parent == under || parent.ends_with(&format!("/{under}"));
                    if file_ok && under_ok && !lower.contains("debug") && !lower.contains("development") {
                        chosen = Some(i);
                        break;
                    }
                }
                let Some(i) = chosen else {
                    if def.required.contains(want) {
                        return Err(format!("{} has no {want}", asset.name));
                    }
                    continue;
                };
                let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
                let target = dir.join(want);
                fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let tmp = target.with_extension("launcher-tmp");
                let mut out = fs::File::create(&tmp).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                drop(out);
                fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
                ctx.log(format!("  {want}"));
                written.push(rel(&ctx.root, &target));
            }
            let _ = fs::remove_file(&zip_path);
            record(ctx, def.id, written, &format!("{repo} {}", release.tag_name), release.tag_name.clone())?;
            Ok(format!("{} {} installed", def.name, release.tag_name))
        }
        Source::GithubArchive { repo } => {
            ctx.log(format!("{}: reading the latest {repo} release", def.name));
            let release = crate::builds::fetch_latest(repo)?;
            let asset = release
                .assets
                .iter()
                .find(|a| {
                    let n = a.name.to_lowercase();
                    (n.ends_with(".7z") || n.ends_with(".zip")) && !n.contains("debug") && !n.contains("pdb")
                })
                .ok_or_else(|| format!("{repo} {}: no archive", release.tag_name))?;
            let archive_path = work.join(&asset.name);
            ctx.log(format!("{}: downloading {} ({})", def.name, asset.name, util::human_bytes(asset.size)));
            crate::builds::download_cancellable(&asset.browser_download_url, &archive_path, Some(&ctx.cancel), |p| {
                ctx.progress(base + span * 0.85 * p.fraction, format!("{} {}", def.name, p.stage));
            })?;
            let out_dir = work.join("extract");
            let _ = fs::remove_dir_all(&out_dir);
            fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            ctx.progress(base + span * 0.9, format!("{} extracting", def.name));
            extract_any(&archive_path, &out_dir)?;
            // Find the folder that holds the main DLL.
            let main = def.required[0];
            let src = find_file(&out_dir, main, 4)
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .ok_or_else(|| format!("{} has no {main}", asset.name))?;
            let mut written = Vec::new();
            let mut skipped = 0;
            copy_tree_filtered(&src, &src, &dir, &ctx.root, &mut written, &mut skipped)?;
            if skipped > 0 {
                ctx.log(format!("  kept {skipped} existing package files untouched"));
            }
            let _ = fs::remove_dir_all(&out_dir);
            let _ = fs::remove_file(&archive_path);
            record(ctx, def.id, written.clone(), &format!("{repo} {}", release.tag_name), release.tag_name.clone())?;
            Ok(format!("{} {} installed ({} files)", def.name, release.tag_name, written.len()))
        }
        Source::Manual => Err(format!(
            "{} has no public download. Use “Find on this PC” or “Import…”.",
            def.name
        )),
        Source::BuiltIn { .. } => Err(format!(
            "{} is part of the layer's larp.exe: install or update the build (Library → Updates) to get it.",
            def.name
        )),
    }
}

fn find_file(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut dirs = Vec::new();
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            dirs.push(p);
        } else if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            return Some(p);
        }
    }
    if depth == 0 {
        return None;
    }
    dirs.into_iter().find_map(|d| find_file(&d, name, depth - 1))
}

fn copy_tree_filtered(
    base: &Path,
    dir: &Path,
    dest: &Path,
    root: &Path,
    written: &mut Vec<String>,
    skipped: &mut usize,
) -> Result<(), String> {
    for e in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        if p.is_dir() {
            if lower.contains("licen") || lower.starts_with('!') || lower == "docs" {
                continue;
            }
            copy_tree_filtered(base, &p, dest, root, written, skipped)?;
            continue;
        }
        if lower.ends_with(".bat") || lower.ends_with(".sh") || lower.ends_with(".md") || lower.ends_with(".txt") || lower.starts_with('!') {
            continue;
        }
        let relative = p.strip_prefix(base).unwrap_or(&p);
        let target = dest.join(relative);
        if target.exists() && !is_launcher_file(root, &target) {
            *skipped += 1;
            continue;
        }
        copy_atomic(&p, &target)?;
        written.push(rel(root, &target));
    }
    Ok(())
}

fn is_launcher_file(_root: &Path, target: &Path) -> bool {
    // A file we put there earlier (re-install over ourselves) is fine to replace.
    let name = target.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.starts_with("optiscaler") || name.starts_with("libxess") || name.starts_with("fakenvapi") || name.ends_with(".ini")
}

pub fn extract_any(archive: &Path, out: &Path) -> Result<(), String> {
    let lower = archive.to_string_lossy().to_lowercase();
    if lower.ends_with(".zip") {
        let file = fs::File::open(archive).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        return zip.extract(out).map_err(|e| e.to_string());
    }
    let a = archive.display().to_string();
    let o = out.display().to_string();
    let tarball = [".tar.gz", ".tgz", ".tar.xz", ".tar.bz2", ".tar"].iter().any(|e| lower.ends_with(e));
    let mut seven: Vec<(String, Vec<String>)> = Vec::new();
    for tool in ["7z", "7za", "7zz", "C:\\Program Files\\7-Zip\\7z.exe", "C:\\Program Files (x86)\\7-Zip\\7z.exe"] {
        seven.push((tool.to_string(), vec!["x".into(), "-y".into(), format!("-o{o}"), a.clone()]));
    }
    let tar: Vec<(String, Vec<String>)> = vec![
        ("bsdtar".into(), vec!["-xf".into(), a.clone(), "-C".into(), o.clone()]),
        ("tar".into(), vec!["-xf".into(), a.clone(), "-C".into(), o.clone()]),
    ];
    // 7-Zip unpacks a .tar.gz to the inner .tar only; tar tools do both steps.
    let mut tools = if tarball { tar } else { seven.clone() };
    if tarball {
        tools.extend(seven);
    } else {
        tools.extend(vec![
            ("bsdtar".into(), vec!["-xf".into(), a.clone(), "-C".into(), o.clone()]),
            ("tar".into(), vec!["-xf".into(), a.clone(), "-C".into(), o.clone()]),
        ]);
    }
    let mut tried = Vec::new();
    for (tool, args) in tools {
        let exists = Path::new(&tool).is_file() || crate::procs::which(&tool).is_some();
        if !exists {
            continue;
        }
        tried.push(tool.clone());
        let mut cmd = std::process::Command::new(&tool);
        cmd.args(&args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if cmd.status().map(|s| s.success()).unwrap_or(false) {
            // 7-Zip on a .tar.gz leaves just the .tar; unpack that second layer.
            if tarball && tool != "bsdtar" && tool != "tar" {
                if let Some(inner) = single_tar_in(out) {
                    let ok = std::process::Command::new(&tool)
                        .args(["x", "-y", &format!("-o{o}"), &inner.display().to_string()])
                        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
                        .status().map(|s| s.success()).unwrap_or(false);
                    if !ok {
                        return Err(format!("could not unpack the tar inside the archive with {tool}"));
                    }
                    let _ = fs::remove_file(&inner);
                }
            }
            return Ok(());
        }
    }
    if tried.is_empty() {
        Err("no 7-Zip extractor found: install 7-Zip (Windows) or p7zip / libarchive (Linux)".into())
    } else {
        Err(format!("could not extract the archive (tried {})", tried.join(", ")))
    }
}

fn single_tar_in(dir: &Path) -> Option<PathBuf> {
    let mut entries = fs::read_dir(dir).ok()?.flatten();
    let first = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    let path = first.path();
    (path.is_file() && path.extension().is_some_and(|e| e == "tar")).then_some(path)
}

fn seven_zip_program() -> Option<String> {
    for tool in ["7z", "7za", "7zz"] {
        if crate::procs::which(tool).is_some() {
            return Some(tool.to_string());
        }
    }
    for path in ["C:\\Program Files\\7-Zip\\7z.exe", "C:\\Program Files (x86)\\7-Zip\\7z.exe"] {
        if Path::new(path).is_file() {
            return Some(path.to_string());
        }
    }
    None
}

pub fn has_7zip() -> bool {
    seven_zip_program().is_some()
}

/// Unpackers that can turn a Windows installer (NSIS, MSI, Inno, CAB) into
/// its program files without running it. 7-Zip covers most; innoextract and
/// msitools cover Inno Setup and MSI installers 7-Zip sometimes refuses.
pub fn installer_tool_names() -> Vec<String> {
    let mut tools = Vec::new();
    if let Some(seven) = seven_zip_program() {
        tools.push(seven);
    }
    for tool in ["bsdtar", "innoextract", "msiextract", "cabextract"] {
        if crate::procs::which(tool).is_some() {
            tools.push(tool.to_string());
        }
    }
    tools
}

pub fn has_installer_extractor() -> bool {
    !installer_tool_names().is_empty()
}

pub fn run_installer_tool(tool: &str, archive: &Path, out: &Path) -> Result<(), String> {
    let base = Path::new(tool)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut cmd = std::process::Command::new(tool);
    if base.starts_with("7z") {
        cmd.args(["x", "-y", &format!("-o{}", out.display()), &archive.display().to_string()]);
    } else if base == "bsdtar" {
        cmd.args(["-xf", &archive.display().to_string(), "-C", &out.display().to_string()]);
    } else if base.starts_with("innoextract") {
        cmd.args(["-e", "-d", &out.display().to_string(), &archive.display().to_string()]);
    } else if base.starts_with("msiextract") {
        cmd.args(["-C", &out.display().to_string(), &archive.display().to_string()]);
    } else if base.starts_with("cabextract") {
        cmd.args(["-q", "-d", &out.display().to_string(), &archive.display().to_string()]);
    } else {
        return Err(format!("unknown installer tool {tool}"));
    }
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "{} exited with {:?}: {}",
            base,
            o.status.code(),
            String::from_utf8_lossy(&o.stderr).trim().chars().take(180).collect::<String>()
        )),
        Err(e) => Err(format!("could not start {base}: {e}")),
    }
}

/// Copy a copy found on this PC (or picked by the user) into place.
pub fn import(def: &'static Def, from: &Path, ctx: &Ctx, found: &[Found]) -> Result<String, String> {
    let dir = ctx.root.join(def.dir);
    let mut written = Vec::new();
    if def.whole_dir {
        let src = if from.is_dir() { from.to_path_buf() } else { from.parent().map(Path::to_path_buf).unwrap_or_default() };
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        copy_dir_all(&src, &dir, &ctx.root, &mut written)?;
    } else if def.id == "streamline" {
        let src = if from.is_dir() { from.to_path_buf() } else { from.parent().map(Path::to_path_buf).unwrap_or_default() };
        for e in fs::read_dir(&src).map_err(|e| e.to_string())?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let l = name.to_lowercase();
            if l.starts_with("sl.") && l.ends_with(".dll") {
                let target = dir.join(&name);
                copy_atomic(&e.path(), &target)?;
                written.push(rel(&ctx.root, &target));
            }
        }
    } else if from.is_dir() {
        for f in def.required.iter().chain(def.extra) {
            if let Some(p) = find_file(from, f, 2) {
                let target = dir.join(f);
                copy_atomic(&p, &target)?;
                written.push(rel(&ctx.root, &target));
            }
        }
    } else {
        let name = from.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let canonical = def
            .required
            .iter()
            .chain(def.extra)
            .find(|f| f.eq_ignore_ascii_case(&name))
            .copied()
            .unwrap_or(def.required.first().copied().unwrap_or(""));
        if canonical.is_empty() {
            return Err("nothing to import".into());
        }
        let target = dir.join(canonical);
        copy_atomic(from, &target)?;
        written.push(rel(&ctx.root, &target));
        // Bring the best sibling files too (DLSS: dlssg / dlssd from wherever they are newest).
        for extra in def.extra {
            if dir.join(extra).exists() {
                continue;
            }
            if let Some(best) = best_for(found, def.id, extra) {
                let target = dir.join(extra);
                copy_atomic(&best.path, &target)?;
                written.push(rel(&ctx.root, &target));
                ctx.log(format!("  {extra} from {}", best.path.display()));
            }
        }
    }
    if written.is_empty() {
        return Err(format!("no {} files at {}", def.name, from.display()));
    }
    let version = def.required.first().and_then(|f| pe_version_cached(&dir.join(f))).unwrap_or_default();
    record(ctx, def.id, written.clone(), &format!("copied from {}", from.display()), version.clone())?;
    Ok(format!(
        "{} installed from this PC{} ({} files)",
        def.name,
        if version.is_empty() { String::new() } else { format!(", {version}") },
        written.len()
    ))
}

fn copy_dir_all(src: &Path, dest: &Path, root: &Path, written: &mut Vec<String>) -> Result<(), String> {
    for e in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let t = dest.join(e.file_name());
        if p.is_dir() {
            fs::create_dir_all(&t).map_err(|e| e.to_string())?;
            copy_dir_all(&p, &t, root, written)?;
        } else {
            copy_atomic(&p, &t)?;
            written.push(rel(root, &t));
        }
    }
    Ok(())
}

/// Delete a component. Launcher-added files come from the manifest; files that
/// shipped with the package are only removed when `include_package` is set.
pub fn remove(def: &'static Def, root: &Path, manifest_path: &Path, include_package: bool) -> Result<(usize, u64), String> {
    let mut m = Manifest::load(manifest_path);
    let mut count = 0;
    let mut bytes = 0;
    let mut paths: Vec<PathBuf> = m
        .installed
        .get(def.id)
        .map(|r| r.files.iter().map(|f| root.join(f)).collect())
        .unwrap_or_default();
    if include_package {
        let dir = root.join(def.dir);
        if def.whole_dir {
            paths.push(dir.clone());
        } else {
            for f in def.required.iter().chain(def.extra) {
                paths.push(dir.join(f));
            }
        }
    }
    paths.sort();
    paths.dedup();
    let mut dirs = std::collections::BTreeSet::new();
    for p in paths {
        if !p.starts_with(root) {
            continue; // never outside the program folder
        }
        if p.is_dir() {
            bytes += util::dir_size(&p, 8);
            fs::remove_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            count += 1;
        } else if p.exists() {
            bytes += fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            count += 1;
            if let Some(parent) = p.parent() {
                dirs.insert(parent.to_path_buf());
            }
        }
    }
    // Remove folders left empty (deepest first), but never bin/ itself.
    for d in dirs.iter().rev() {
        if d != &root.join("bin") && d.starts_with(root.join("bin")) {
            let _ = fs::remove_dir(d);
        }
    }
    m.installed.remove(def.id);
    m.save(manifest_path)?;
    Ok((count, bytes))
}

/// Which components this machine should have.
pub fn wanted(def: &Def, render_vendor: &str) -> bool {
    match def.need {
        Need::Recommended => true,
        Need::Nvidia => render_vendor == "nvidia",
        Need::Optional => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions_of_shipped_dlls() {
        let dll = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bin/dlss/nvngx_dlss.dll");
        if dll.exists() {
            assert!(is_pe_x64(&dll));
            let v = pe_version(&dll).expect("version");
            assert!(v.0 >= 3, "{v:?}");
        }
    }

    #[test]
    fn mvfg_is_installed_when_larp_exe_has_it() {
        let root = std::env::temp_dir().join(format!("llauncher-mvfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        let manifest = Manifest::default();
        let mvfg = def("mvfg").unwrap();
        // No larp.exe: not present, and never offered as a download.
        assert!(!status_one(mvfg, &root, &root, &manifest).present);
        fs::write(root.join("bin/larp.exe"), b"MZ....frame generator: dlss, fsr, MVFG, ditto....").unwrap();
        let st = status_one(mvfg, &root, &root, &manifest);
        assert!(st.present && !st.partial);
        assert_eq!(st.origin, Some(Origin::Package));
        assert!(matches!(mvfg.source, Source::BuiltIn { .. }));
        let _ = fs::remove_dir_all(&root);
    }
}
