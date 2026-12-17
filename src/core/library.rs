//! The build library: every source of builds (the built-in Larp repository,
//! projects tracked by PortWatch, and any number of GitHub repositories the
//! user adds), every build installed from them (release packages, git clones,
//! local folders), which one is active, and how each one starts.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use serde::{Deserialize, Serialize};

use crate::procs::TaskMsg;
use crate::util;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Builtin,
    PortWatch,
    Custom,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub name: String,
    /// owner/repo on GitHub.
    pub repo: String,
    #[serde(default)]
    pub branch: String,
    pub origin: Origin,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub added: u64,
    /// Per-source release channel: "all", "stable" or "test".
    #[serde(default)]
    pub channel: String,
    /// Install new releases of this source automatically when checked.
    #[serde(default)]
    pub auto_download: bool,
}

impl Source {
    pub fn channel_or_all(&self) -> &str {
        match self.channel.as_str() {
            "stable" | "test" => self.channel.as_str(),
            _ => "all",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum InstallKind {
    Release { tag: String, asset: String },
    Clone { branch: String },
    Local,
}

impl InstallKind {
    pub fn label(&self) -> &'static str {
        match self {
            InstallKind::Release { .. } => "release installed by LLauncher",
            InstallKind::Clone { .. } => "git clone made by LLauncher",
            InstallKind::Local => "folder added by you",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum Layout {
    /// bin/larp.exe + linux/run.sh: every launcher feature applies.
    Larp,
    /// A start script at the build's root (run.sh, launch.sh, run.bat, launch.ps1).
    Script { script: String },
    /// A Windows executable to run (natively on Windows, through Proton on Linux).
    Exe { exe: String },
    /// A Linux-native executable such as an AppImage, run directly on Linux.
    Native { file: String },
    /// Source that has to be built first.
    Source { build: String },
    Unknown,
}

impl Layout {
    pub fn label(&self) -> String {
        match self {
            Layout::Larp => "Larp layout".into(),
            Layout::Script { script } => format!("script: {script}"),
            Layout::Exe { exe } => format!("exe: {exe}"),
            Layout::Native { file } => format!("native: {file}"),
            Layout::Source { build } => format!("source, build with {build}"),
            Layout::Unknown => "unknown layout".into(),
        }
    }
    pub fn runnable(&self) -> bool {
        matches!(self, Layout::Larp | Layout::Script { .. } | Layout::Exe { .. } | Layout::Native { .. })
    }
}

/// Where a build keeps its game data and caches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Isolation {
    /// The common Proton prefix, settings, saves and caches (default).
    #[default]
    Shared,
    /// Shared prefix, settings and saves; its own shader and pipeline caches,
    /// so switching builds does not throw away translated or warmed shaders.
    Caches,
    /// Its own prefix, settings.ini, saves and caches. Needed to run this
    /// build at the same time as another one.
    Separate,
}

impl Isolation {
    pub fn label(self) -> &'static str {
        match self {
            Isolation::Shared => "shared storage",
            Isolation::Caches => "own caches",
            Isolation::Separate => "separate storage",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Isolation::Shared => "shared",
            Isolation::Caches => "caches",
            Isolation::Separate => "separate",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "shared" => Some(Isolation::Shared),
            "caches" => Some(Isolation::Caches),
            "separate" => Some(Isolation::Separate),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Install {
    pub id: String,
    pub source: String,
    pub name: String,
    pub kind: InstallKind,
    pub path: PathBuf,
    pub layout: Layout,
    pub added: u64,
    /// User override of the start command (empty = by layout).
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub env: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub isolation: Isolation,
    /// This build's own launcher profile (used when per-build profiles are on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<std::collections::BTreeMap<String, String>>,
    /// Per-build Proton folder override (empty = the launcher's default).
    #[serde(default)]
    pub proton: String,
    /// Command prefix such as `gamemoderun mangohud`.
    #[serde(default)]
    pub wrapper: String,
    /// Shell command run before the game starts.
    #[serde(default)]
    pub pre_launch: String,
    /// Shell command run after the game exits.
    #[serde(default)]
    pub post_launch: String,
}

impl Install {
    /// Folder name for this build's version inside its own cache folder, when
    /// the id alone does not pin the version (local folders and git clones,
    /// whose contents change in place). Release builds already carry the tag
    /// in their id, so they get `None`.
    pub fn version_key(&self) -> Option<String> {
        let v = slug(&self.version);
        if v.is_empty() || self.id.ends_with(&v) {
            return None;
        }
        Some(format!("v-{}", v.chars().take(40).collect::<String>()))
    }
}

/// The version a source checkout is at: its BUILD.txt tag, else the short
/// commit it has checked out.
pub fn checkout_version(dir: &Path) -> String {
    crate::builds::build_info(dir)
        .map(|b| b.tag)
        .filter(|t| !t.is_empty())
        .or_else(|| git_head(dir).map(|h| h.chars().take(12).collect()))
        .unwrap_or_default()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Library {
    pub sources: Vec<Source>,
    pub installs: Vec<Install>,
    pub active: Option<String>,
}

pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Accepts owner/repo, https://github.com/owner/repo(.git), git@github.com:owner/repo.
pub fn parse_repo(input: &str) -> Option<String> {
    let t = input.trim().trim_end_matches('/').trim_end_matches(".git");
    let t = t
        .strip_prefix("https://github.com/")
        .or_else(|| t.strip_prefix("http://github.com/"))
        .or_else(|| t.strip_prefix("github.com/"))
        .or_else(|| t.strip_prefix("git@github.com:"))
        .unwrap_or(t);
    let mut parts = t.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (ok(owner) && ok(repo)).then(|| format!("{owner}/{repo}"))
}

impl Library {
    pub fn load(path: &Path) -> Self {
        let mut lib: Library = util::read_text(path).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        // LarpCity is no longer a built-in favourite: drop old built-in sources
        // so every source is an ordinary, removable entry.
        let mut removed_builtin = false;
        if lib.sources.iter().any(|s| s.origin == Origin::Builtin) {
            lib.sources.retain(|s| s.origin != Origin::Builtin);
            removed_builtin = true;
        }
        // Drop installs whose folder is gone.
        lib.installs.retain(|i| i.path.exists());
        // Older launchers unpacked packages that wrap themselves in one folder
        // (LarpCity's zips hold Larp/...) without flattening it, so the entry
        // pointed one level above the build. Point it at the build itself.
        let mut repaired = false;
        for install in &mut lib.installs {
            let root = package_root(&install.path);
            if root != install.path {
                install.path = root;
                install.layout = detect_layout(&install.path);
                repaired = true;
            } else if install.layout == Layout::Unknown {
                // Files may have been fixed outside the launcher (or unpacked
                // by an older version); pick the layout up again.
                let detected = detect_layout(&install.path);
                if detected != Layout::Unknown {
                    install.layout = detected;
                    repaired = true;
                }
            } else if let Layout::Exe { exe } = &install.layout {
                // Older installs picked the GUI launcher exe (revive.exe) over
                // the sibling runtime (revive-runtime.exe). Upgrade them.
                let p = install.path.join(exe);
                let lower = exe.to_lowercase();
                if !lower.contains("runtime")
                    && let (Some(parent), Some(stem)) = (p.parent(), p.file_stem())
                {
                    let cand = parent.join(format!("{}-runtime.exe", stem.to_string_lossy()));
                    if cand.is_file()
                        && let Ok(rel) = cand.strip_prefix(&install.path)
                    {
                        install.layout = Layout::Exe { exe: rel.to_string_lossy().to_string() };
                        repaired = true;
                    }
                }
            }
        }
        if repaired || removed_builtin {
            let _ = lib.save(path);
        }
        if let Some(a) = &lib.active
            && !lib.installs.iter().any(|i| &i.id == a) {
                lib.active = None;
            }
        lib
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        util::write_text(path, &text).map_err(|e| e.to_string())
    }

    pub fn source(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    pub fn active_install(&self) -> Option<&Install> {
        let id = self.active.as_ref()?;
        self.installs.iter().find(|i| &i.id == id)
    }

    pub fn add_source(&mut self, repo: &str, name: &str, origin: Origin, note: &str) -> Result<String, String> {
        let repo = parse_repo(repo).ok_or("not a GitHub repository (owner/repo or a github.com link)")?;
        if let Some(existing) = self.sources.iter().find(|s| s.repo.eq_ignore_ascii_case(&repo)) {
            return Err(format!("{} is already a source ({})", repo, existing.name));
        }
        let mut id = slug(&repo);
        while self.sources.iter().any(|s| s.id == id) {
            id.push('x');
        }
        self.sources.push(Source {
            id: id.clone(),
            name: if name.trim().is_empty() { repo.clone() } else { name.trim().to_string() },
            repo,
            branch: String::new(),
            origin,
            note: note.to_string(),
            added: util::now_secs(),
            channel: "all".into(),
            auto_download: false,
        });
        Ok(id)
    }

    /// Register a folder that already holds a build (e.g. a Larp package).
    pub fn register_local(&mut self, path: &Path, name: &str) -> Option<String> {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(existing) = self.installs.iter().find(|i| fs::canonicalize(&i.path).unwrap_or_else(|_| i.path.clone()) == canonical) {
            return Some(existing.id.clone());
        }
        let layout = detect_layout(path);
        if layout == Layout::Unknown {
            return None;
        }
        let id = format!("local-{}", slug(name));
        let mut unique = id.clone();
        let mut n = 2;
        while self.installs.iter().any(|i| i.id == unique) {
            unique = format!("{id}-{n}");
            n += 1;
        }
        let version = crate::builds::build_info(path).map(|b| b.tag).unwrap_or_default();
        let source = String::new();
        self.installs.push(Install {
            id: unique.clone(),
            source,
            name: name.to_string(),
            kind: InstallKind::Local,
            path: path.to_path_buf(),
            layout,
            added: util::now_secs(),
            command: String::new(),
            env: String::new(),
            version,
            // Own shader and pipeline caches by default, so switching
            // between builds keeps each one warm.
            isolation: Isolation::Caches,
            profile: None,
            proton: String::new(),
            wrapper: String::new(),
            pre_launch: String::new(),
            post_launch: String::new(),
        });
        Some(unique)
    }
}

/// Folders on this PC that already hold builds: the launcher's old home, the
/// folders next to it, ~/Games.
pub fn discover_local(extra: &[PathBuf]) -> Vec<PathBuf> {
    let home = util::home_dir();
    let mut roots: Vec<PathBuf> = extra.to_vec();
    roots.push(home.join("Games"));
    roots.push(home.join("games"));
    let mut out = Vec::new();
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 3 {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') || ["pfx", "target", "node_modules", "steamapps", "game", "drive_c"].contains(&name.as_str()) {
                continue;
            }
            if looks_like_build(&p) {
                out.push(p);
                continue;
            }
            walk(&p, depth + 1, out);
        }
    }
    for r in roots {
        if looks_like_build(&r) {
            out.push(r.clone());
        }
        walk(&r, 0, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

fn looks_like_build(p: &Path) -> bool {
    if p.join("bin").join("larp.exe").is_file()
        || p.join("linux").join("run.sh").is_file()
        || (p.join("run.sh").is_file() && (p.join("Cargo.toml").is_file() || p.join("run.conf").is_file() || p.join("run.conf.default").is_file()))
    {
        return true;
    }
    let Ok(entries) = fs::read_dir(p) else { return false };
    entries.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.ends_with(".exe") || n.ends_with(".appimage") || ["run.sh", "play.sh", "launch.sh", "start.sh"].contains(&n.as_str())
    })
}

const SKIP_DIRS: &[&str] = &[
    ".git", "node_modules", "__macosx", "target", "pfx", "drive_c", "shaders", "docs", "licenses", "logs",
    "cmakefiles", "incremental", "deps", "obj",
];
const HELPER_MARKS: &[&str] = &[
    "setup", "install", "unins", "vc_redist", "dxsetup", "crash", "update", "get-runtime", "redist",
    "report", "helper", "watch", "self-test", "package", "build", "publish",
];

fn find_layout_candidates(
    dir: &Path,
    base: &Path,
    depth: usize,
    scripts: &mut Vec<(usize, String)>,
    natives: &mut Vec<(usize, String)>,
    exes: &mut Vec<(usize, String, bool)>,
) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        if lower.starts_with('.') || lower.starts_with('$') {
            continue;
        }
        if p.is_dir() {
            // Cargo's target is huge, but its release/debug binaries (host and
            // cross targets such as x86_64-pc-windows-gnu/release) are what a
            // built Rust source checkout starts.
            if lower == "target" {
                let count = |s: &Vec<(usize, String)>, n: &Vec<(usize, String)>, e: &Vec<(usize, String, bool)>| s.len() + n.len() + e.len();
                let before = count(scripts, natives, exes);
                for sub in ["release", "debug"] {
                    let d = p.join(sub);
                    if d.is_dir() {
                        find_output_candidates(&d, base, depth + 1, scripts, natives, exes);
                    }
                }
                if count(scripts, natives, exes) == before
                    && let Ok(entries) = fs::read_dir(&p)
                {
                    for entry in entries.flatten() {
                        let triple = entry.path();
                        if !triple.is_dir() {
                            continue;
                        }
                        for sub in ["release", "debug"] {
                            let d = triple.join(sub);
                            if d.is_dir() {
                                find_output_candidates(&d, base, depth + 1, scripts, natives, exes);
                            }
                        }
                    }
                }
                continue;
            }
            if depth >= 3 || SKIP_DIRS.contains(&lower.as_str()) {
                continue;
            }
            find_layout_candidates(&p, base, depth + 1, scripts, natives, exes);
            continue;
        }
        classify_file(&p, base, depth, scripts, natives, exes);
    }
}

fn classify_file(path: &Path, base: &Path, depth: usize, scripts: &mut Vec<(usize, String)>, natives: &mut Vec<(usize, String)>, exes: &mut Vec<(usize, String, bool)>) {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let lower = name.to_lowercase();
    let rel = path.strip_prefix(base).unwrap_or(path).to_string_lossy().replace('\\', "/");
    if lower.ends_with(".exe") {
        let helper = HELPER_MARKS.iter().any(|m| lower.contains(m));
        if !helper {
            exes.push((depth, rel, lower.contains("launcher")));
        }
    } else if lower.ends_with(".appimage") {
        natives.push((depth, rel));
    } else if lower.ends_with(".sh") {
        if !cfg!(windows) {
            let stem = lower.trim_end_matches(".sh");
            let wants = ["run", "play", "launch", "start"].iter().any(|k| stem == *k || stem.starts_with(&format!("{k}-")) || stem.starts_with(&format!("{k}_")) || stem.ends_with(&format!("-{k}")));
            let helper = HELPER_MARKS.iter().any(|m| stem.contains(m));
            if wants && !helper {
                scripts.push((depth, rel));
            }
        }
    } else if cfg!(windows) && (lower.ends_with(".ps1") || lower.ends_with(".bat") || lower.ends_with(".cmd")) {
        let stem = lower.rsplit_once('.').map(|(s, _)| s).unwrap_or(&lower);
        let wants = ["run", "play", "launch", "start"].iter().any(|k| stem == *k || stem.starts_with(&format!("{k}-")) || stem.starts_with(&format!("{k}_")));
        let helper = HELPER_MARKS.iter().any(|m| stem.contains(m));
        if wants && !helper {
            scripts.push((depth, rel));
        }
    } else if !cfg!(windows) && is_elf(path) {
        let helper = HELPER_MARKS.iter().any(|m| lower.contains(m));
        if !helper {
            natives.push((depth, rel));
        }
    }
}

fn is_elf(path: &Path) -> bool {
    use std::io::Read;
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if name.contains(".so") || name.ends_with(".o") || name.ends_with(".a") || name.ends_with(".rlib") {
        return false;
    }
    let Ok(meta) = fs::metadata(path) else { return false };
    if !meta.is_file() || meta.len() < 4 {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    let Ok(mut f) = fs::File::open(path) else { return false };
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic).is_ok() && magic == *b"\x7fELF"
}

fn find_output_candidates(dir: &Path, base: &Path, depth: usize, scripts: &mut Vec<(usize, String)>, natives: &mut Vec<(usize, String)>, exes: &mut Vec<(usize, String, bool)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file() {
            classify_file(&p, base, depth, scripts, natives, exes);
        }
    }
}

fn node_build_command(dir: &Path) -> Option<String> {
    let pkg = dir.join("package.json");
    let text = util::read_text(&pkg)?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let scripts = json.get("scripts")?;
    if scripts.get("build").is_none() && scripts.get("tauri").is_none() {
        return None;
    }
    let manager = if dir.join("bun.lock").is_file() || dir.join("bun.lockb").is_file() {
        "bun"
    } else if dir.join("pnpm-lock.yaml").is_file() {
        "pnpm"
    } else if dir.join("yarn.lock").is_file() {
        "yarn"
    } else {
        "npm"
    };
    let install = match manager {
        "bun" => "bun install && ",
        "pnpm" => "pnpm install && ",
        "yarn" => "yarn install && ",
        "npm" if dir.join("package-lock.json").is_file() || dir.join("npm-shrinkwrap.json").is_file() => "npm ci && ",
        _ => "npm install && ",
    };
    let script = if scripts.get("build").is_some() { "build" } else { "tauri build" };
    Some(match manager {
        "bun" => format!("{install}bun run {script}"),
        "pnpm" => format!("{install}pnpm run {script}"),
        "yarn" => format!("{install}yarn {script}"),
        _ => format!("{install}npm run {script}"),
    })
}

/// A Unix shell, including Git Bash on Windows where builds ship build.sh.
pub fn bash_program() -> Option<String> {
    if let Some(p) = crate::procs::which("bash") {
        return Some(p.display().to_string());
    }
    for path in ["C:\\Program Files\\Git\\bin\\bash.exe", "C:\\Program Files\\Git\\usr\\bin\\bash.exe"] {
        if Path::new(path).is_file() {
            return Some(path.to_string());
        }
    }
    None
}

pub fn bash_available() -> bool {
    bash_program().is_some()
}

/// How a source checkout builds, from the files it actually ships.
pub fn source_build_marker(dir: &Path) -> Option<String> {
    let scripts: [(&str, &str, bool); 5] = [
        ("build.sh", "build.sh", bash_available()),
        ("install.sh", "install.sh", bash_available()),
        ("build.ps1", "build.ps1", cfg!(windows) || crate::procs::which("pwsh").is_some()),
        ("build.bat", "build.bat", cfg!(windows)),
        ("build.cmd", "build.cmd", cfg!(windows)),
    ];
    let markers: [(&str, &str); 7] = [
        ("Cargo.toml", "cargo build --release"),
        ("CMakeLists.txt", "cmake"),
        ("meson.build", "meson"),
        ("go.mod", "go build"),
        ("Makefile", "make"),
        ("GNUmakefile", "make"),
        ("makefile", "make"),
    ];
    // Prefer a build script that can run on this platform, so a Windows
    // build.ps1 beside Cargo.toml does not hide cargo on Linux.
    for (file, how, available) in scripts {
        if available && dir.join(file).is_file() {
            return Some(how.to_string());
        }
    }
    for (file, how) in markers {
        if dir.join(file).is_file() {
            return Some(how.to_string());
        }
    }
    if let Ok(entries) = fs::read_dir(dir) {
        let dotnet = entries
            .flatten()
            .any(|e| {
                let p = e.path();
                p.is_file()
                    && p.extension()
                        .and_then(|x| x.to_str())
                        .is_some_and(|x| x.eq_ignore_ascii_case("sln") || x.eq_ignore_ascii_case("csproj"))
            });
        if dotnet {
            return Some("dotnet build".into());
        }
    }
    if let Some(found) = node_build_command(dir) {
        return Some(found);
    }
    // No runnable build tool here, but keep the marker so the launcher can
    // say what tool is missing (e.g. build.ps1 on Linux without pwsh).
    for (file, how, _) in scripts {
        if dir.join(file).is_file() {
            return Some(how.to_string());
        }
    }
    None
}

/// Pick how a folder starts, whatever its package looks like: a Larp build,
/// a native Linux script or AppImage, or a Windows executable (run directly
/// on Windows and through Proton on Linux). Looking a few folders deep covers
/// the wrapper folders and layouts the top community builds ship.
pub fn detect_layout(dir: &Path) -> Layout {
    if dir.join("bin").join("larp.exe").is_file() {
        return Layout::Larp;
    }
    let mut scripts = Vec::new();
    let mut natives = Vec::new();
    let mut exes = Vec::new();
    find_layout_candidates(dir, dir, 0, &mut scripts, &mut natives, &mut exes);
    scripts.sort();
    natives.sort_by_key(|(depth, path)| (path.to_lowercase().contains("launcher"), *depth, path.len(), path.clone()));
    let build = source_build_marker(dir);
    // A repository with a build system but only dev helper scripts is source
    // code, not a runnable package. Once the build leaves an executable (in
    // the tree or Cargo's target/release), that artifact starts instead.
    if let Some(build) = &build {
        sort_exes(&mut exes);
        let native = natives.iter().cloned().find(|(_, p)| in_build_output(p));
        let exe = exes.iter().cloned().find(|(_, p, _)| in_build_output(p));
        if cfg!(unix) {
            if let Some((_, file)) = native {
                return Layout::Native { file };
            }
        }
        if let Some((_, exe, _)) = exe {
            return Layout::Exe { exe };
        }
        if let Some((_, file)) = natives.iter().cloned().find(|(_, p)| in_build_output(p)) {
            return Layout::Native { file };
        }
        return Layout::Source { build: build.clone() };
    }
    if let Some((_, script)) = scripts.first() {
        return Layout::Script { script: script.clone() };
    }
    if cfg!(target_os = "linux") || cfg!(unix) {
        if let Some((_, file)) = natives.first() {
            return Layout::Native { file: file.clone() };
        }
    }
    // Prefer a real program over a launcher/helper, then a shallow, short path.
    if let Some((_, exe, _)) = pick_exe(&mut exes) {
        return Layout::Exe { exe };
    }
    if cfg!(unix)
        && let Some((_, file)) = natives.first() {
            return Layout::Native { file: file.clone() };
        }
    // A package that wraps everything in one folder.
    if let Ok(entries) = fs::read_dir(dir) {
        let dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() && !SKIP_DIRS.contains(&p.file_name().unwrap_or_default().to_string_lossy().to_lowercase().as_str()))
            .collect();
        if dirs.len() == 1 {
            let inner = detect_layout(&dirs[0]);
            if inner != Layout::Unknown {
                let prefix = dirs[0].file_name().unwrap_or_default().to_string_lossy().to_string();
                return match inner {
                    Layout::Script { script } => Layout::Script { script: format!("{prefix}/{script}") },
                    Layout::Exe { exe } => Layout::Exe { exe: format!("{prefix}/{exe}") },
                    Layout::Native { file } => Layout::Native { file: format!("{prefix}/{file}") },
                    other => other,
                };
            }
        }
    }
    Layout::Unknown
}

/// Prefer a runtime over a GUI launcher when a package ships both (ReVIve:
/// revive-runtime.exe + revive.exe; forks: *-runtime.exe).
fn sort_exes(exes: &mut Vec<(usize, String, bool)>) {
    exes.sort_by_key(|(depth, path, launcher)| {
        let lower = path.to_lowercase();
        let runtime = lower.contains("runtime") || lower.contains("core");
        (*launcher, !runtime, *depth, path.len())
    });
}

fn pick_exe(exes: &mut Vec<(usize, String, bool)>) -> Option<(usize, String, bool)> {
    sort_exes(exes);
    exes.first().cloned()
}

fn in_build_output(rel: &str) -> bool {
    let rel = rel.to_lowercase();
    !rel.contains('/')
        || ["target/", "build/", "build-", "dist/", "out/", "bin/", "release/", "binaries/", "publish/", "cmake-build-", "x64/", "x86/"]
            .iter()
            .any(|p| rel.starts_with(p))
}

// ---------------------------------------------------------------------------
// Git clones
// ---------------------------------------------------------------------------

pub fn git_available() -> bool {
    crate::procs::which("git").is_some()
}

fn run_streaming(mut cmd: std::process::Command, tx: &Sender<TaskMsg>, cancel: &AtomicBool, base: f32, span: f32) -> Result<(), String> {
    use std::io::Read as _;
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("could not start: {e}"))?;
    let stdout = child.stdout.take();
    let tx_out = tx.clone();
    let out_thread = std::thread::spawn(move || {
        if let Some(out) = stdout {
            use std::io::BufRead;
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx_out.send(TaskMsg::Log(crate::procs::strip_ansi(&line)));
            }
        }
    });
    // git writes progress to stderr with \r; split on both.
    if let Some(mut err) = child.stderr.take() {
        let mut buf = [0u8; 4096];
        let mut line = String::new();
        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                return Err("cancelled".into());
            }
            let n = err.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            for ch in String::from_utf8_lossy(&buf[..n]).chars() {
                if ch == '\r' || ch == '\n' {
                    let l = line.trim().to_string();
                    line.clear();
                    if l.is_empty() {
                        continue;
                    }
                    if let Some(pct) = git_percent(&l) {
                        let _ = tx.send(TaskMsg::Progress(base + span * pct, l.clone()));
                        if ch == '\r' {
                            continue;
                        }
                    }
                    let _ = tx.send(TaskMsg::Log(crate::procs::strip_ansi(&l)));
                } else {
                    line.push(ch);
                }
            }
        }
    }
    let _ = out_thread.join();
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("exited with {:?}", status.code())) }
}

fn git_percent(line: &str) -> Option<f32> {
    // "Receiving objects:  45% (450/1000)" → weight phases into one bar.
    let phase = if line.starts_with("Counting") || line.starts_with("remote: Counting") {
        (0.0, 0.05)
    } else if line.starts_with("Compressing") || line.starts_with("remote: Compressing") {
        (0.05, 0.05)
    } else if line.starts_with("Receiving") {
        (0.10, 0.70)
    } else if line.starts_with("Resolving") {
        (0.80, 0.10)
    } else if line.starts_with("Updating files") || line.starts_with("Checking out") {
        (0.90, 0.10)
    } else {
        return None;
    };
    let pct: f32 = line.split('%').next()?.rsplit(' ').next()?.trim().parse().ok()?;
    Some(phase.0 + phase.1 * pct / 100.0)
}

pub fn clone(repo: &str, branch: &str, dest: &Path, shallow: bool, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    if !git_available() {
        return Err("git is not installed (Arch: pacman -S git; Windows: winget install Git.Git)".into());
    }
    if dest.exists() && fs::read_dir(dest).map(|mut d| d.next().is_some()).unwrap_or(false) {
        return Err(format!("{} already exists; update it instead", dest.display()));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut cmd = std::process::Command::new("git");
    cmd.arg("clone").arg("--progress").arg("--recurse-submodules");
    if shallow {
        cmd.args(["--depth", "1", "--shallow-submodules"]);
    }
    if !branch.trim().is_empty() {
        cmd.args(["--branch", branch.trim(), "--single-branch"]);
    }
    cmd.arg(format!("https://github.com/{repo}.git")).arg(dest);
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    let result = run_streaming(cmd, tx, cancel, 0.0, 1.0);
    if result.is_err() {
        let _ = fs::remove_dir_all(dest); // never leave a half clone behind
    }
    result
}

pub fn pull(dir: &Path, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<String, String> {
    let before = git_head(dir).unwrap_or_default();
    let mut fetch = std::process::Command::new("git");
    fetch.arg("-C").arg(dir).args(["fetch", "--progress", "--depth", "1", "origin"]);
    if let Some(branch) = git_branch(dir) {
        fetch.arg(branch);
    }
    fetch.env("GIT_TERMINAL_PROMPT", "0");
    run_streaming(fetch, tx, cancel, 0.0, 0.8)?;
    let mut merge = std::process::Command::new("git");
    merge.arg("-C").arg(dir).args(["merge", "--ff-only", "FETCH_HEAD"]);
    if run_streaming(merge, tx, cancel, 0.8, 0.1).is_err() {
        // A shallow history or a rewritten branch: move to the fetched head,
        // keeping local edits in a stash so nothing is lost.
        let _ = tx.send(TaskMsg::Log("Fast-forward was not possible; stashing local changes and moving to the new head.".into()));
        let mut stash = std::process::Command::new("git");
        stash.arg("-C").arg(dir).args(["stash", "push", "--include-untracked", "-m", "llauncher before update"]);
        let _ = run_streaming(stash, tx, cancel, 0.9, 0.02);
        let mut reset = std::process::Command::new("git");
        reset.arg("-C").arg(dir).args(["reset", "--hard", "FETCH_HEAD"]);
        run_streaming(reset, tx, cancel, 0.92, 0.05)?;
    }
    let mut sub = std::process::Command::new("git");
    sub.arg("-C").arg(dir).args(["submodule", "update", "--init", "--recursive", "--depth", "1"]);
    let _ = run_streaming(sub, tx, cancel, 0.97, 0.03);
    let after = git_head(dir).unwrap_or_default();
    Ok(if before == after {
        "Already up to date.".into()
    } else {
        format!("Updated {} → {}", before.get(..8).unwrap_or(""), after.get(..8).unwrap_or(""))
    })
}

/// Remove build artifacts and other ignored files (git clean -fdX).
pub fn clean_ignored(dir: &Path, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C").arg(dir).args(["clean", "-fdX"]);
    run_streaming(cmd, tx, cancel, 0.0, 1.0)
}

pub fn git_head(dir: &Path) -> Option<String> {
    crate::hardware::run("git", &["-C", &dir.display().to_string(), "rev-parse", "HEAD"]).map(|s| s.trim().to_string())
}

pub fn git_branch(dir: &Path) -> Option<String> {
    crate::hardware::run("git", &["-C", &dir.display().to_string(), "rev-parse", "--abbrev-ref", "HEAD"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "HEAD")
}

pub fn git_summary(dir: &Path) -> Option<String> {
    crate::hardware::run("git", &["-C", &dir.display().to_string(), "log", "-1", "--format=%h · %cr · %s"]).map(|s| s.trim().to_string())
}

/// Build a source checkout with its own script. Runs the project's code: the
/// UI asks first and shows the exact command.
pub fn build_command(dir: &Path, how: &str) -> Option<std::process::Command> {
    let shell = |line: &str| {
        let mut c = if cfg!(windows) {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", line]);
            c
        } else {
            let mut c = std::process::Command::new("sh");
            c.args(["-c", line]);
            c
        };
        c.current_dir(dir);
        c
    };
    let mut cmd = match how {
        "build.sh" | "install.sh" => {
            let mut c = std::process::Command::new(bash_program().unwrap_or_else(|| "bash".into()));
            let script = dir.join(how).to_string_lossy().replace('\\', "/");
            c.arg(script);
            c
        }
        "build.ps1" => {
            let mut c = std::process::Command::new(if cfg!(windows) { "powershell" } else { "pwsh" });
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(dir.join(how));
            c
        }
        "build.bat" | "build.cmd" => {
            if !cfg!(windows) {
                return None;
            }
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", &format!("\"{}\"", dir.join(how).display())]);
            c
        }
        "cargo build --release" => {
            let mut c = std::process::Command::new("cargo");
            c.args(["build", "--release"]);
            c
        }
        "cmake" => return Some(shell("cmake -S . -B build && cmake --build build")),
        "meson" => return Some(shell("meson setup build && meson compile -C build")),
        "go build" => {
            let line = if cfg!(windows) {
                "if not exist build mkdir build && go build -o build ."
            } else {
                "mkdir -p build && go build -o build ."
            };
            return Some(shell(line));
        }
        "make" => {
            let mut c = std::process::Command::new("make");
            c.current_dir(dir);
            c
        }
        "dotnet build" => {
            let mut c = std::process::Command::new("dotnet");
            c.args(["build", "-c", "Release"]);
            c
        }
        h if h.contains(" && ") || h.starts_with("npm ") || h.starts_with("pnpm ") || h.starts_with("yarn ") || h.starts_with("bun ") => {
            return Some(shell(h));
        }
        _ => return None,
    };
    cmd.current_dir(dir);
    Some(cmd)
}

/// Run a prebuilt command with progress logging (used by cross-builds).
pub fn run_command(cmd: std::process::Command, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    run_streaming(cmd, tx, cancel, 0.0, 1.0)
}

pub fn run_build(dir: &Path, how: &str, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    let cmd = build_command(dir, how).ok_or_else(|| format!("no known way to build with {how}"))?;
    run_streaming(cmd, tx, cancel, 0.0, 1.0)
}

/// Extract a release package into a fresh folder of the library.
/// The folder of a package that holds a Larp build: `dir` itself, or the one
/// sub-folder that does when the package wraps itself in a folder (LarpCity's
/// zips hold `Larp/...`). Larp builds are run from their root (bin/larp.exe,
/// linux/run.sh), so the entry must point there, not one level above.
/// Script and exe layouts already carry the sub-folder in their own path.
pub fn package_root(dir: &Path) -> PathBuf {
    let is_larp = |p: &Path| p.join("bin").join("larp.exe").is_file() || p.join("linux").join("run.sh").is_file();
    if is_larp(dir) {
        return dir.to_path_buf();
    }
    let Ok(entries) = fs::read_dir(dir) else { return dir.to_path_buf() };
    let found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            !name.starts_with('.') && !name.starts_with('$') && name != "__MACOSX"
        })
        .filter(|p| is_larp(p))
        .collect();
    match found.as_slice() {
        [only] => only.clone(),
        _ => dir.to_path_buf(),
    }
}

/// Move the contents of a single wrapper folder up into `dest`.
fn flatten_wrapper(dest: &Path) -> Result<(), String> {
    let inner = package_root(dest);
    if inner == dest {
        return Ok(());
    }
    // Only flatten when the wrapper is the package's only content (plus junk).
    let others = fs::read_dir(dest)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| *p != inner)
        .filter(|p| {
            p.file_name()
                .map(|n| {
                    let n = n.to_string_lossy();
                    n != "__MACOSX" && !n.starts_with('$')
                })
                .unwrap_or(true)
        })
        .count();
    if others > 0 {
        return Ok(());
    }
    // Rename the wrapper aside first: it may share a name with something inside it.
    let staging = dest.join(".llauncher-unwrap");
    fs::rename(&inner, &staging).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(&staging).map_err(|e| e.to_string())?.flatten() {
        fs::rename(entry.path(), dest.join(entry.file_name())).map_err(|e| e.to_string())?;
    }
    fs::remove_dir_all(&staging).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(dest.join("__MACOSX"));
    Ok(())
}

/// Marker written into a linux/ folder the launcher copied from another build.
pub const BORROWED_MARKER: &str = ".llauncher-borrowed";

/// Windows-only Larp packages (forks such as larp-amd) ship bin/larp.exe but
/// no linux/ scripts. run.sh finds its build from its own folder (linux/..),
/// so the same scripts work for any Larp build: copy linux/ from another
/// installed Larp build that has it (the most recently added first).
///
/// Ok(None): nothing to do (not a Larp build, or it has its own scripts).
/// Ok(Some(source)): scripts copied from `source`.
/// Err: no installed build has Linux scripts to lend.
pub fn borrow_linux_scripts(target: &Path, installs: &[Install]) -> Result<Option<PathBuf>, String> {
    let has_scripts = |p: &Path| p.join("linux").join("run.sh").is_file() && p.join("linux").join("common.sh").is_file();
    if !target.join("bin").join("larp.exe").is_file() || has_scripts(target) {
        return Ok(None);
    }
    let mut donors: Vec<&Install> = installs
        .iter()
        .filter(|i| i.path != target && has_scripts(&i.path) && !i.path.join("linux").join(BORROWED_MARKER).exists())
        .collect();
    donors.sort_by_key(|i| std::cmp::Reverse(i.added));
    let Some(donor) = donors.first() else {
        return Err(format!(
            "{} is a Windows-only package: it has bin/larp.exe but no linux/ scripts to start it through Proton. \
             Install the LarpCity (larp) Linux build once (Library → Updates); the launcher then copies its linux/ scripts \
             into Windows-only builds automatically. The LarpCity build itself does not need to be the active one.",
            target.display()
        ));
    };
    let from = donor.path.join("linux");
    let to = target.join("linux");
    copy_dir(&from, &to)?;
    #[cfg(unix)]
    mark_scripts_executable(&to, 2);
    let _ = fs::write(to.join(BORROWED_MARKER), format!("Copied by LLauncher from {}\n", donor.path.display()));
    Ok(Some(donor.path.clone()))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for e in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?.flatten() {
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &dest)?;
        } else {
            fs::copy(&p, &dest).map_err(|err| format!("{} → {}: {err}", p.display(), dest.display()))?;
        }
    }
    Ok(())
}

pub fn install_package(archive: &Path, dest: &Path) -> Result<Layout, String> {
    if dest.exists() {
        fs::remove_dir_all(dest).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let lower = archive.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let is_archive = [".zip", ".7z", ".rar", ".tar", ".tar.gz", ".tar.xz", ".tar.bz2", ".tgz"].iter().any(|e| lower.ends_with(e));
    let is_installer = crate::builds::is_installer_name(&lower);
    let result: Result<(), String> = if is_archive {
        crate::components::extract_any(archive, dest).and_then(|_| flatten_wrapper(dest))
    } else if is_installer {
        let tools = crate::components::installer_tool_names();
        if tools.is_empty() {
            Err("no installer unpacker found: install 7-Zip, innoextract or msitools, or use Source in PortWatch".into())
        } else {
            let mut errors = Vec::new();
            let mut unpacked = false;
            for tool in &tools {
                let _ = fs::remove_dir_all(dest);
                if let Err(e) = fs::create_dir_all(dest) {
                    errors.push(format!("{tool}: {e}"));
                    continue;
                }
                match crate::components::run_installer_tool(tool, archive, dest) {
                    Ok(()) => {
                        let _ = flatten_wrapper(dest);
                        if detect_layout(dest) != Layout::Unknown {
                            unpacked = true;
                            break;
                        }
                        errors.push(format!("{tool}: unpacked but held no runnable program"));
                    }
                    Err(e) => errors.push(e),
                }
            }
            if unpacked {
                Ok(())
            } else {
                Err(format!(
                    "could not unpack the installer ({}). Install innoextract (pacman -S innoextract) or msitools (pacman -S msitools) and retry, or use Source in PortWatch.",
                    errors.join("; ")
                ))
            }
        }
    } else {
        // Single-file releases: a standalone .exe, AppImage, .msi, …
        fs::copy(archive, dest.join(&lower)).map(|_| ()).map_err(|e| e.to_string())
    };
    if let Err(e) = result {
        let _ = fs::remove_dir_all(dest);
        return Err(e);
    }
    #[cfg(unix)]
    {
        mark_scripts_executable(dest, 4);
        mark_appimages_executable(dest, 4);
    }
    Ok(detect_layout(dest))
}

#[cfg(unix)]
fn mark_appimages_executable(dir: &Path, depth: usize) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            mark_appimages_executable(&p, depth - 1);
        } else if p.file_name().map(|n| n.to_string_lossy().to_lowercase().ends_with(".appimage")).unwrap_or(false)
            && let Ok(meta) = fs::metadata(&p) {
                let mut perm = meta.permissions();
                perm.set_mode(perm.mode() | 0o755);
                let _ = fs::set_permissions(&p, perm);
            }
    }
}

#[cfg(unix)]
fn mark_scripts_executable(dir: &Path, depth: usize) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            mark_scripts_executable(&p, depth - 1);
        } else if p.extension().and_then(|x| x.to_str()) == Some("sh")
            && let Ok(meta) = fs::metadata(&p) {
                let mut perm = meta.permissions();
                perm.set_mode(perm.mode() | 0o755);
                let _ = fs::set_permissions(&p, perm);
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repo_forms() {
        assert_eq!(parse_repo("larpcity/larp").as_deref(), Some("larpcity/larp"));
        assert_eq!(parse_repo("https://github.com/a-b/c.d.git").as_deref(), Some("a-b/c.d"));
        assert_eq!(parse_repo("git@github.com:o/r").as_deref(), Some("o/r"));
        assert_eq!(parse_repo("not a repo"), None);
    }

    #[test]
    fn git_progress_is_monotonic_across_phases() {
        let a = git_percent("Receiving objects:  50% (5/10)").unwrap();
        let b = git_percent("Resolving deltas:  10% (1/10)").unwrap();
        assert!(b > a);
    }

    #[test]
    fn a_wrapped_package_is_flattened() {
        let dest = std::env::temp_dir().join(format!("llauncher-unwrap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dest);
        // Larp/ wraps the build, and holds a folder also named Larp.
        fs::create_dir_all(dest.join("Larp/linux")).unwrap();
        fs::create_dir_all(dest.join("Larp/bin")).unwrap();
        fs::create_dir_all(dest.join("Larp/Larp")).unwrap();
        fs::write(dest.join("Larp/linux/run.sh"), "#!/bin/sh\n").unwrap();
        fs::write(dest.join("Larp/bin/larp.exe"), "MZ").unwrap();
        fs::write(dest.join("Larp/BUILD.txt"), "LarpCity v1 - Linux/Proton (FULL)\n").unwrap();
        assert_eq!(package_root(&dest), dest.join("Larp"));
        flatten_wrapper(&dest).unwrap();
        assert!(dest.join("linux/run.sh").is_file());
        assert!(dest.join("BUILD.txt").is_file());
        assert!(dest.join("Larp").is_dir());
        assert_eq!(package_root(&dest), dest);
        assert_eq!(detect_layout(&dest), Layout::Larp);
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn windows_only_builds_borrow_linux_scripts() {
        let base = std::env::temp_dir().join(format!("llauncher-borrow-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let linux_build = base.join("larp");
        let win_build = base.join("larp-amd");
        fs::create_dir_all(linux_build.join("linux")).unwrap();
        fs::create_dir_all(linux_build.join("bin")).unwrap();
        fs::write(linux_build.join("linux/run.sh"), "#!/bin/bash\n").unwrap();
        fs::write(linux_build.join("linux/common.sh"), "\n").unwrap();
        fs::create_dir_all(win_build.join("bin")).unwrap();
        fs::write(win_build.join("bin/larp.exe"), "MZ").unwrap();
        let install = |path: &Path, added| Install {
            id: path.display().to_string(),
            source: String::new(),
            name: String::new(),
            kind: InstallKind::Local,
            path: path.to_path_buf(),
            layout: Layout::Larp,
            added,
            command: String::new(),
            env: String::new(),
            version: String::new(),
            isolation: Default::default(),
            profile: None,
            proton: String::new(),
            wrapper: String::new(),
            pre_launch: String::new(),
            post_launch: String::new(),
        };
        // No donor yet: a clear error.
        assert!(borrow_linux_scripts(&win_build, &[install(&win_build, 2)]).is_err());
        let all = [install(&linux_build, 1), install(&win_build, 2)];
        assert_eq!(borrow_linux_scripts(&win_build, &all).unwrap(), Some(linux_build.clone()));
        assert!(win_build.join("linux/run.sh").is_file());
        assert!(win_build.join("linux").join(BORROWED_MARKER).is_file());
        // Second time, and for a build with its own scripts: nothing to do.
        assert_eq!(borrow_linux_scripts(&win_build, &all).unwrap(), None);
        assert_eq!(borrow_linux_scripts(&linux_build, &all).unwrap(), None);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_catalog_entry_needs_a_repo() {
        assert_eq!(parse_repo("owner/repo").as_deref(), Some("owner/repo"));
    }

    #[test]
    fn detects_nested_windows_and_native_layouts() {
        let base = std::env::temp_dir().join(format!("llauncher-layout-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        // Wrapped Windows package with a helper and a launcher beside the program.
        let win = base.join("win");
        fs::create_dir_all(win.join("dist")).unwrap();
        fs::write(win.join("dist/setup.exe"), "MZ").unwrap();
        fs::write(win.join("dist/foo-launcher.exe"), "MZ").unwrap();
        fs::write(win.join("dist/foo.exe"), "MZ").unwrap();
        assert_eq!(detect_layout(&win), Layout::Exe { exe: "dist/foo.exe".into() });
        // Linux-native AppImage package (Unix-only, like the detector).
        #[cfg(unix)]
        {
            let linux = base.join("native");
            fs::create_dir_all(&linux).unwrap();
            fs::write(linux.join("SlaktarnVI.AppImage"), "ELF").unwrap();
            assert_eq!(detect_layout(&linux), Layout::Native { file: "SlaktarnVI.AppImage".into() });
        }
        // A linux/run.sh package without larp.exe is a script, not a Larp build.
        #[cfg(unix)]
        {
            let script = base.join("script");
            fs::create_dir_all(script.join("scripts")).unwrap();
            fs::write(script.join("scripts/run.sh"), "#!/bin/sh\n").unwrap();
            assert_eq!(detect_layout(&script), Layout::Script { script: "scripts/run.sh".into() });
        }
        #[cfg(windows)]
        {
            let script = base.join("script");
            fs::create_dir_all(script.join("scripts")).unwrap();
            fs::write(script.join("scripts/run.cmd"), "@echo off\n").unwrap();
            assert_eq!(detect_layout(&script), Layout::Script { script: "scripts/run.cmd".into() });
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn single_file_packages_are_installed_as_files() {
        let base = std::env::temp_dir().join(format!("llauncher-single-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let src = base.join("port-gellhorn.exe");
        fs::write(&src, b"MZ").unwrap();
        let dest = base.join("install");
        let layout = install_package(&src, &dest).unwrap();
        assert_eq!(layout, Layout::Exe { exe: "port-gellhorn.exe".into() });
        assert!(dest.join("port-gellhorn.exe").is_file());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn tar_gz_packages_are_unpacked_fully() {
        let base = std::env::temp_dir().join(format!("llauncher-targz-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src = base.join("pkg");
        fs::create_dir_all(src.join("vodka/linux")).unwrap();
        fs::write(src.join("vodka/linux/run.sh"), "#!/bin/sh\n").unwrap();
        fs::write(src.join("vodka/vodka.exe"), "MZ").unwrap();
        let archive = base.join("vodka-linux-x86_64.tar.gz");
        let made = std::process::Command::new("tar")
            .args(["-czf", archive.to_str().unwrap(), "-C", src.to_str().unwrap(), "vodka"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !made {
            let _ = fs::remove_dir_all(&base);
            return;
        }
        let dest = base.join("install");
        let layout = install_package(&archive, &dest).unwrap();
        #[cfg(unix)]
        assert_eq!(layout, Layout::Script { script: "linux/run.sh".into() });
        #[cfg(windows)]
        assert_eq!(layout, Layout::Exe { exe: "vodka.exe".into() });
        assert!(dest.join("linux/run.sh").is_file());
        assert!(!dest.join("vodka-linux-x86_64.tar").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn source_builds_are_source_until_an_artifact_exists() {
        let base = std::env::temp_dir().join(format!("llauncher-srcbuild-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("scripts")).unwrap();
        fs::write(base.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        fs::write(base.join("scripts/run.sh"), "#!/bin/sh\n").unwrap();
        assert_eq!(detect_layout(&base), Layout::Source { build: "cargo build --release".into() });
        fs::create_dir_all(base.join("target/release")).unwrap();
        fs::write(base.join("target/release/demo.exe"), "MZ").unwrap();
        assert_eq!(detect_layout(&base), Layout::Exe { exe: "target/release/demo.exe".into() });
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let bin = base.join("target/release/app");
            fs::write(&bin, b"\x7fELF\x02\x01\x01\x00").unwrap();
            let mut perm = fs::metadata(&bin).unwrap().permissions();
            perm.set_mode(0o755);
            fs::set_permissions(&bin, perm).unwrap();
            // The Linux binary wins over the cross-built Windows exe on Linux.
            assert_eq!(detect_layout(&base), Layout::Native { file: "target/release/app".into() });
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn more_source_build_systems_are_detected() {
        let base = std::env::temp_dir().join(format!("llauncher-buildsys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("Makefile"), "all:\n").unwrap();
        assert_eq!(source_build_marker(&base).as_deref(), Some("make"));
        fs::remove_file(base.join("Makefile")).unwrap();
        fs::write(base.join("go.mod"), "module demo\n").unwrap();
        fs::write(base.join("meson.build"), "project('demo')\n").unwrap();
        fs::write(base.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        assert_eq!(source_build_marker(&base).as_deref(), Some("cargo build --release"));
        fs::remove_file(base.join("Cargo.toml")).unwrap();
        assert_eq!(source_build_marker(&base).as_deref(), Some("meson"));
        fs::remove_file(base.join("meson.build")).unwrap();
        assert_eq!(source_build_marker(&base).as_deref(), Some("go build"));
        fs::remove_file(base.join("go.mod")).unwrap();
        assert_eq!(source_build_marker(&base), None);
        fs::create_dir_all(base.join("src")).unwrap();
        fs::write(base.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(base.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();
        fs::write(base.join("pnpm-lock.yaml"), "lockfileVersion: 9\n").unwrap();
        assert_eq!(source_build_marker(&base).as_deref(), Some("pnpm install && pnpm run build"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn installer_exe_is_unpacked_into_a_runnable_folder() {
        if !crate::components::has_installer_extractor() {
            return;
        }
        let base = std::env::temp_dir().join(format!("llauncher-installer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let payload = base.join("payload");
        fs::create_dir_all(payload.join("bin")).unwrap();
        fs::write(payload.join("bin/Game.exe"), "MZ").unwrap();
        let archive = base.join("Game-v1-Setup.exe");
        let made = std::process::Command::new("7z")
            .current_dir(&payload)
            .args(["a", "-t7z", archive.to_str().unwrap(), "bin/Game.exe"])
            .stdout(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !made {
            let _ = fs::remove_dir_all(&base);
            return;
        }
        let dest = base.join("install");
        let layout = install_package(&archive, &dest).unwrap();
        assert_eq!(layout, Layout::Exe { exe: "bin/Game.exe".into() });
        assert!(dest.join("bin/Game.exe").is_file());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn built_in_larpcity_source_is_not_a_favourite() {
        let dir = std::env::temp_dir().join(format!("llauncher-lib-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("library.json");
        fs::write(&path, r#"{"sources":[{"id":"larp","name":"LarpCity","repo":"larpcity/larp","origin":"builtin"},{"id":"v","name":"v","repo":"a/b","origin":"custom"}],"installs":[],"active":null}"#).unwrap();
        let lib = Library::load(&path);
        assert_eq!(lib.sources.len(), 1);
        assert_eq!(lib.sources[0].id, "v");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_key_only_for_builds_that_change_in_place() {
        let mk = |id: &str, version: &str| Install {
            id: id.into(),
            source: "larp".into(),
            name: id.into(),
            kind: InstallKind::Local,
            path: PathBuf::new(),
            layout: Layout::Larp,
            added: 0,
            command: String::new(),
            env: String::new(),
            version: version.into(),
            isolation: Isolation::Caches,
            profile: None,
            proton: String::new(),
            wrapper: String::new(),
            pre_launch: String::new(),
            post_launch: String::new(),
        };
        assert_eq!(mk("larp-v1-2-0", "v1.2.0").version_key(), None, "release ids already name the version");
        assert_eq!(mk("local-larp", "v1.2.0").version_key().as_deref(), Some("v-v1-2-0"));
        assert_eq!(mk("larp-git", "0123456789ab").version_key().as_deref(), Some("v-0123456789ab"));
        assert_eq!(mk("larp-git", "").version_key(), None);
    }

    #[test]
    fn prefers_runtime_over_gui_launcher_exe() {
        let dir = std::env::temp_dir().join(format!("llauncher-runtime-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("revive.exe"), b"MZ").unwrap();
        fs::write(dir.join("revive-runtime.exe"), b"MZ").unwrap();
        match detect_layout(&dir) {
            Layout::Exe { exe, .. } => assert_eq!(exe, "revive-runtime.exe"),
            other => panic!("expected Exe, got {other:?}"),
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
