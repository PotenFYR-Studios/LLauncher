//! Release discovery and installation.
//!
//! The project publishes one release per platform/flavour, each with a FULL and
//! an UPDATE zip plus SHA256SUMS.txt. The launcher reads the releases API, ranks
//! the assets for this machine, verifies the checksum and installs with a
//! rollback archive.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::platform::Os;
use crate::util;

pub const REPO: &str = "larpcity/larp";
const API: &str = "https://api.github.com";

static TOKEN: std::sync::OnceLock<std::sync::Mutex<String>> = std::sync::OnceLock::new();

/// Optional GitHub token: raises the API limit from 60 to 5,000 requests an hour.
pub fn set_token(token: &str) {
    let cell = TOKEN.get_or_init(|| std::sync::Mutex::new(String::new()));
    if let Ok(mut t) = cell.lock() {
        *t = token.trim().to_string();
    }
}

fn api_get(url: &str) -> Result<String, String> {
    let mut request = ureq::get(url)
        .header("User-Agent", "llauncher")
        .header("Accept", "application/vnd.github+json");
    let token = TOKEN.get().and_then(|t| t.lock().ok().map(|t| t.clone())).unwrap_or_default();
    if !token.is_empty() {
        request = request.header("Authorization", &format!("Bearer {token}"));
    }
    let response = request.call().map_err(|e| {
        let text = e.to_string();
        if text.contains("403") || text.contains("429") {
            format!("GitHub refused the request ({text}); the hourly limit may be used up. Add a token in Tools.")
        } else if text.contains("451") {
            "this repository is disabled on GitHub (HTTP 451, legal takedown)".to_string()
        } else if text.contains("404") {
            "repository or release not found (HTTP 404)".to_string()
        } else {
            text
        }
    })?;
    response.into_body().read_to_string().map_err(|e| e.to_string())
}

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub name: String,
    pub body: Option<String>,
    pub prerelease: bool,
    pub draft: bool,
    pub published_at: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
    /// GitHub's own `sha256:...` digest, when the upload has one.
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BuildOs {
    Linux,
    Windows,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flavor {
    Nvidia,
    Amd,
    Arc,
    Generic,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Full,
    Update,
    /// A portable package without a FULL/UPDATE label (most PortWatch builds).
    Package,
    /// An installer wizard, not something the launcher can run directly.
    Installer,
    Sums,
    Other,
}

impl Kind {
    /// A package that can be installed and run by the launcher.
    pub fn package(self) -> bool {
        matches!(self, Kind::Full | Kind::Update | Kind::Package)
    }
}

/// Same rule as `Asset::kind` for an installer file name, usable before a
/// download exists.
pub fn is_installer_name(name: &str) -> bool {
    let l = name.to_lowercase();
    l.ends_with(".msi")
        || (l.ends_with(".exe") && (l.contains("setup") || l.contains("installer") || l.contains("install-")))
}

impl Asset {
    pub fn os(&self) -> BuildOs {
        let n = self.name.to_lowercase();
        if n.contains("linux") || n.contains("appimage") || n.contains("flatpak") {
            BuildOs::Linux
        } else if n.contains("macos") || n.contains("darwin") || n.contains("osx") || n.ends_with(".dmg") {
            BuildOs::Other
        } else if n.contains("win")
            || n.contains("x64")
            || n.contains("x86_64")
            || n.contains("amd64")
            || n.ends_with(".exe")
            || n.ends_with(".msi")
        {
            BuildOs::Windows
        } else {
            BuildOs::Other
        }
    }

    fn archive(&self) -> bool {
        let n = self.name.to_lowercase();
        [".zip", ".7z", ".rar", ".tar", ".tar.gz", ".tar.xz", ".tar.bz2", ".tgz"].iter().any(|e| n.ends_with(e))
    }

    pub fn flavor(&self) -> Flavor {
        let n = self.name.to_lowercase();
        if n.contains("nvidia") {
            Flavor::Nvidia
        } else if n.contains("amd") || n.contains("radeon") {
            Flavor::Amd
        } else if n.contains("arc") || n.contains("intel") {
            Flavor::Arc
        } else {
            Flavor::Generic
        }
    }

    pub fn kind(&self) -> Kind {
        let n = self.name.to_uppercase();
        let l = self.name.to_lowercase();
        if n.contains("SHA256SUMS")
            || l.ends_with(".sha256")
            || l.ends_with(".sha256sum")
            || l.ends_with(".sig")
        {
            Kind::Sums
        } else if [".txt", ".json", ".yml", ".yaml", ".md", ".pdb", ".sbom"].iter().any(|e| l.ends_with(e)) {
            Kind::Other
        } else if l.contains("source-")
            || l.contains("-source.")
            || l.contains("diagnostic")
            || l.contains("symbols")
        {
            Kind::Other
        } else if n.contains("UPDATE") && self.archive() {
            Kind::Update
        } else if n.contains("FULL") && self.archive() {
            Kind::Full
        } else if l.ends_with(".msi")
            || (l.ends_with(".exe") && (l.contains("setup") || l.contains("installer") || l.contains("install-")))
        {
            Kind::Installer
        } else if self.archive() || l.ends_with(".exe") || l.ends_with(".appimage") {
            Kind::Package
        } else {
            Kind::Other
        }
    }

    pub fn is_package(&self) -> bool {
        self.kind().package()
    }

    pub fn human_size(&self) -> String {
        util::human_bytes(self.size)
    }

    /// A flavour label that names the default Windows build correctly.
    pub fn flavor_label(&self) -> &'static str {
        match (self.os(), self.flavor()) {
            (BuildOs::Windows, Flavor::Generic) => "NVIDIA (default)",
            (_, Flavor::Nvidia) => "NVIDIA",
            (_, Flavor::Amd) => "AMD",
            (_, Flavor::Arc) => "Intel Arc",
            _ => "generic",
        }
    }

    /// 0..=100: how well this asset fits this machine. A Windows package
    /// stays usable on Linux through Proton, just ranked below a native one.
    pub fn fit(&self, os: Os, vendor: &str) -> i32 {
        let mut score = match (os, self.os()) {
            (Os::Linux, BuildOs::Linux) | (Os::Windows, BuildOs::Windows) => 50,
            (Os::Linux, BuildOs::Windows) => 25,
            (_, BuildOs::Other) => 15,
            _ => -25,
        };
        let vendor = vendor.to_lowercase();
        // Unflavoured Windows packages are the NVIDIA default build.
        let (flavor_score, flavor_ok) = match self.flavor() {
            Flavor::Generic if self.os() == BuildOs::Windows => {
                if vendor == "nvidia" { (18, true) } else { (6, false) }
            }
            Flavor::Generic => (18, true),
            Flavor::Nvidia => (25, vendor == "nvidia"),
            Flavor::Amd => (25, vendor == "amd"),
            Flavor::Arc => (25, vendor == "intel"),
        };
        if flavor_ok {
            score += flavor_score;
        } else {
            score -= 15;
        }
        match self.kind() {
            Kind::Full | Kind::Update | Kind::Package => {}
            _ => score -= 10,
        }
        score
    }
}

impl Release {
    pub fn date(&self) -> String {
        self.published_at
            .as_deref()
            .map(|s| s.get(..10).unwrap_or(s).to_string())
            .unwrap_or_default()
    }

    pub fn short_body(&self) -> String {
        let body = self.body.clone().unwrap_or_default();
        let mut text = String::new();
        for line in body.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(">") {
                continue;
            }
            text.push_str(line.trim_start_matches('#').trim());
            text.push(' ');
            if text.len() > 260 {
                break;
            }
        }
        text.trim().to_string()
    }
}

pub fn fetch_releases() -> Result<Vec<Release>, String> {
    fetch_releases_for(REPO)
}

pub fn fetch_releases_for(repo: &str) -> Result<Vec<Release>, String> {
    let url = format!("{API}/repos/{repo}/releases?per_page=40");
    let text = api_get(&url).map_err(|e| format!("{repo}: {e}"))?;
    let releases: Vec<Release> =
        serde_json::from_str(&text).map_err(|e| format!("parsing releases: {e}"))?;
    Ok(releases.into_iter().filter(|r| !r.draft).collect())
}

pub fn sums_asset(release: &Release) -> Option<&Asset> {
    release.assets.iter().find(|a| a.kind() == Kind::Sums)
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub stage: String,
    pub done: u64,
    #[allow(dead_code)]
    pub total: u64,
    pub fraction: f32,
}

pub fn download(url: &str, target: &Path, on: impl FnMut(Progress)) -> Result<(), String> {
    download_cancellable(url, target, None, on)
}

/// Download to `<target>.part`, then rename, so a cancelled or broken download
/// never leaves a truncated file in place. Reports speed and time left.
pub fn download_cancellable(
    url: &str,
    target: &Path,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    mut on: impl FnMut(Progress),
) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let part = target.with_extension(format!(
        "{}.part",
        target.extension().and_then(|e| e.to_str()).unwrap_or("bin")
    ));
    // A dropped connection resumes where it stopped (HTTP Range), up to 4
    // times; a .part file left by an earlier run is resumed as well.
    let mut last_err = String::new();
    for attempt in 0..5 {
        if attempt > 0 {
            on(Progress { stage: format!("Connection lost; resuming (try {attempt} of 4)"), done: 0, total: 0, fraction: 0.0 });
            std::thread::sleep(std::time::Duration::from_secs(2 * attempt as u64));
        }
        match download_attempt(url, &part, cancel, &mut on) {
            Ok(()) => {
                fs::rename(&part, target).map_err(|e| e.to_string())?;
                return Ok(());
            }
            Err(Attempt::Cancelled) => {
                let _ = fs::remove_file(&part);
                return Err("cancelled".into());
            }
            Err(Attempt::Fatal(e)) => {
                let _ = fs::remove_file(&part);
                return Err(e);
            }
            Err(Attempt::Retry(e)) => last_err = e,
        }
    }
    Err(format!("download failed after 5 tries: {last_err} (the partial file is kept and resumed next time)"))
}

enum Attempt {
    Cancelled,
    Retry(String),
    Fatal(String),
}

fn download_attempt(
    url: &str,
    part: &Path,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    on: &mut impl FnMut(Progress),
) -> Result<(), Attempt> {
    use std::sync::atomic::Ordering;
    let have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    let mut request = ureq::get(url).header("User-Agent", "llauncher");
    if have > 0 {
        request = request.header("Range", &format!("bytes={have}-"));
    }
    let response = match request.call() {
        Ok(r) => r,
        // 416: the .part is already complete (or the server disagrees); start over.
        Err(ureq::Error::StatusCode(416)) => {
            let _ = fs::remove_file(part);
            return Err(Attempt::Retry("range not satisfiable".into()));
        }
        Err(ureq::Error::StatusCode(code)) if code < 500 => return Err(Attempt::Fatal(format!("download failed: HTTP {code}"))),
        Err(e) => return Err(Attempt::Retry(format!("download failed: {e}"))),
    };
    let resumed = have > 0 && response.status().as_u16() == 206;
    let length: u64 = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let start = if resumed { have } else { 0 };
    let total = if length > 0 { start + length } else { 0 };
    let mut body = response.into_body();
    let mut reader = body.as_reader();
    let mut file = if resumed {
        fs::OpenOptions::new().append(true).open(part).map_err(|e| Attempt::Fatal(e.to_string()))?
    } else {
        fs::File::create(part).map_err(|e| Attempt::Fatal(e.to_string()))?
    };
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = start;
    let started = std::time::Instant::now();
    let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
    loop {
        if cancel.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
            return Err(Attempt::Cancelled);
        }
        let n = match reader.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                let _ = file.flush();
                return Err(Attempt::Retry(e.to_string()));
            }
        };
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| Attempt::Fatal(e.to_string()))?;
        done += n as u64;
        if last.elapsed().as_millis() >= 120 || (total > 0 && done >= total) {
            last = std::time::Instant::now();
            let secs = started.elapsed().as_secs_f64().max(0.05);
            let speed = (done - start) as f64 / secs;
            let eta = if total > done && speed > 1.0 { ((total - done) as f64 / speed) as u64 } else { 0 };
            let stage = if total > 0 {
                format!(
                    "{} / {} · {}/s · {}:{:02} left{}",
                    util::human_bytes(done),
                    util::human_bytes(total),
                    util::human_bytes(speed as u64),
                    eta / 60,
                    eta % 60,
                    if resumed { " · resumed" } else { "" }
                )
            } else {
                format!("{} · {}/s", util::human_bytes(done), util::human_bytes(speed as u64))
            };
            on(Progress { stage, done, total, fraction: if total > 0 { done as f32 / total as f32 } else { 0.0 } });
        }
    }
    file.flush().map_err(|e| Attempt::Fatal(e.to_string()))?;
    if total > 0 && done != total {
        return Err(Attempt::Retry(format!("ended early ({} of {})", util::human_bytes(done), util::human_bytes(total))));
    }
    Ok(())
}

/// The newest non-draft release of any GitHub repository.
pub fn fetch_latest(repo: &str) -> Result<Release, String> {
    let url = format!("{API}/repos/{repo}/releases/latest");
    let text = api_get(&url).map_err(|e| format!("{repo}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{repo}: parsing release: {e}"))
}

/// Parse `SHA256SUMS.txt` (hex, two spaces, name).
pub fn parse_sums(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some(hash), Some(name)) = (parts.next(), parts.next()) {
            out.push((name.trim_start_matches('*').to_string(), hash.to_ascii_lowercase()));
        }
    }
    out
}

pub struct InstallReport {
    pub files: usize,
    pub backup: Option<PathBuf>,
    pub skipped: Vec<String>,
}

/// Extract a package into the program root, keeping user files and archives of
/// the previous install. `protected` names are never overwritten.
pub fn install_zip(
    zip_path: &Path,
    root: &Path,
    cache_dir: &Path,
    tag: &str,
    mut on: impl FnMut(Progress),
) -> Result<InstallReport, String> {
    let file = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("opening zip: {e}"))?;

    // Find the single top-level folder most packages wrap themselves in.
    let mut prefix: Option<String> = None;
    let mut single = true;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(path) = entry.enclosed_name() else { continue };
        let first = path
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .unwrap_or_default();
        match &prefix {
            None => prefix = Some(first),
            Some(existing) => {
                if existing != &first {
                    single = false;
                }
            }
        }
    }
    let strip = if single { prefix } else { None };
    let strip_lower = strip.as_deref().map(str::to_lowercase);
    let strip_known = matches!(
        strip_lower.as_deref(),
        Some("larp") | Some("larpcity") | Some("bin") | Some("linux") | Some("windows")
    ) || strip_lower.as_deref().map(|s| s.starts_with("larp-")).unwrap_or(false);

    // Archive the parts we are about to replace, so Install can be undone.
    let backup_dir = cache_dir.join("updates").join("backups");
    fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
    let backup_path = backup_dir.join(format!("{tag}.zip"));
    if !backup_path.exists() {
        let mut backup = zip::ZipWriter::new(
            fs::File::create(&backup_path).map_err(|e| e.to_string())?,
        );
        let options: zip::write::SimpleFileOptions =
            zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for part in ["bin", "linux", "docs"] {
            let dir = root.join(part);
            if dir.exists() {
                let _ = zip_dir(&mut backup, &dir, part, options);
            }
        }
        backup.finish().map_err(|e| e.to_string())?;
        on(Progress { stage: "Backed up".into(), done: 1, total: 1, fraction: 0.0 });
    }

    let protected = [
        "linux.env",
        "options.ini",
        "controls.ini",
        ".larp-root",
    ];
    let mut report = InstallReport { files: 0, backup: Some(backup_path), skipped: Vec::new() };
    let total_entries = archive.len();

    for i in 0..total_entries {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(entry_path) = entry.enclosed_name() else { continue };
        let mut relative = entry_path.to_path_buf();
        if strip_known {
            let mut components = relative.components();
            components.next();
            relative = components.as_path().to_path_buf();
        }
        if relative.as_os_str().is_empty() {
            continue;
        }
        let rel_text = relative.to_string_lossy().replace('\\', "/");
        let first = rel_text.split('/').next().unwrap_or("");
        if first == "launcher" || first == "target" || first.starts_with('.') {
            continue;
        }
        if protected.contains(&first) {
            report.skipped.push(rel_text.clone());
            continue;
        }
        let target = root.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode));
        }
        report.files += 1;
        on(Progress {
            stage: format!("Installing {rel_text}"),
            done: i as u64,
            total: total_entries as u64,
            fraction: (i as f32 / total_entries.max(1) as f32),
        });
    }
    Ok(report)
}

fn zip_dir<W: Write + std::io::Seek>(
    writer: &mut zip::ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    options: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if path.is_dir() {
            zip_dir(writer, &path, &name, options)?;
        } else {
            writer
                .start_file(name, options)
                .map_err(|e| e.to_string())?;
            let mut file = fs::File::open(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, writer).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn restore_backup(zip_path: &Path, root: &Path) -> Result<usize, String> {
    let file = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut count = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(path) = entry.enclosed_name() else { continue };
        let target = root.join(path);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode));
        }
        count += 1;
    }
    Ok(count)
}

pub fn list_backups(cache_dir: &Path) -> Vec<(String, PathBuf, u64)> {
    let dir = cache_dir.join("updates").join("backups");
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("zip") {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                out.push((name, path, size));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out
}

pub fn describe_os(build_os: BuildOs) -> &'static str {
    match build_os {
        BuildOs::Linux => "Linux / Proton",
        BuildOs::Windows => "Windows",
        BuildOs::Other => "Other",
    }
}



/// Everything BUILD.txt says about the installed build.
#[derive(Clone, Debug, Default)]
pub struct BuildInfo {
    pub title: String,
    pub product: String,
    pub tag: String,
    pub platform: String,
    pub channel: String,
    pub kind: String,
    pub branch: String,
    pub commit: String,
    pub shader_impact: String,
    pub sha256: String,
    pub note: String,
}

impl BuildInfo {
    pub fn short_commit(&self) -> &str {
        self.commit.get(..10).unwrap_or(&self.commit)
    }
    pub fn is_test(&self) -> bool {
        let c = self.channel.to_lowercase();
        c.contains("test") || self.tag.contains("rc") || self.tag.contains("beta")
    }
}

pub fn build_info(root: &Path) -> Option<BuildInfo> {
    let text = util::read_text(&root.join("BUILD.txt"))?;
    let mut info = BuildInfo::default();
    let mut lines = text.lines();
    let first = lines.next()?.trim().to_string();
    info.title = first.clone();
    // "LarpCity v1.3.1-linux-rc.3 - Linux/Proton [Test] (FULL)"
    info.product = first.split_whitespace().next().unwrap_or("").to_string();
    info.tag = first
        .split_whitespace()
        .find(|t| t.starts_with('v') && t.chars().any(|c| c.is_ascii_digit()))
        .map(|t| t.trim_end_matches(',').to_string())
        .unwrap_or_default();
    if let Some((_, rest)) = first.split_once(" - ") {
        let platform = rest.split(['[', '(']).next().unwrap_or("").trim();
        info.platform = platform.to_string();
    }
    if let (Some(a), Some(b)) = (first.find('['), first.find(']'))
        && b > a {
            info.channel = first[a + 1..b].trim().to_string();
        }
    if let (Some(a), Some(b)) = (first.rfind('('), first.rfind(')'))
        && b > a {
            info.kind = first[a + 1..b].trim().to_string();
        }
    for line in lines {
        let line = line.trim();
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim().to_string();
            match key.trim() {
                "Branch" => info.branch = value,
                "Commit" => info.commit = value,
                "Shader Cache Impact" => info.shader_impact = value,
                "larp.exe SHA-256" => info.sha256 = value,
                _ => {
                    if info.note.is_empty() && !line.is_empty() {
                        info.note = line.to_string();
                    }
                }
            }
        } else if info.note.is_empty() && !line.is_empty() {
            info.note = line.to_string();
        }
    }
    Some(info)
}

/// A tag split into (core numbers, is_final, pre-release number), so that
/// v1.3.1 > v1.3.1-rc.3 > v1.3.1-rc.2 > v1.3.0.
pub fn version_order(tag: &str) -> (Vec<u32>, u8, u32) {
    let t = tag.trim_start_matches(['v', 'V']);
    let (core, rest) = match t.find('-') {
        Some(i) => (&t[..i], &t[i + 1..]),
        None => (t, ""),
    };
    let nums: Vec<u32> = core.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    let lower = rest.to_lowercase();
    let pre_markers = ["rc", "beta", "alpha", "pre", "test"];
    let is_pre = pre_markers.iter().any(|m| lower.contains(m));
    let pre_num = lower
        .rsplit(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (nums, if is_pre { 0 } else { 1 }, if is_pre { pre_num } else { 0 })
}

pub fn same_core(a: &str, b: &str) -> bool {
    version_order(a).0 == version_order(b).0
}

/// Downloaded packages waiting in the cache (not rollback archives).
pub fn list_downloads(cache_dir: &Path) -> Vec<(String, PathBuf, u64)> {
    let dir = cache_dir.join("updates");
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let name = entry.file_name().to_string_lossy().to_string();
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                out.push((name, path, size));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> Asset {
        Asset { name: name.into(), size: 1, browser_download_url: String::new(), digest: None }
    }

    #[test]
    fn classifies_project_asset_names() {
        let linux_full = asset("larp-v1.3.1-linux-rc.3-linux-FULL.zip");
        assert_eq!(linux_full.os(), BuildOs::Linux);
        assert_eq!(linux_full.kind(), Kind::Full);
        assert_eq!(linux_full.flavor(), Flavor::Generic);

        let win_amd = asset("larp-v1.3.1-amd-rc.3-windows-amd-UPDATE.zip");
        assert_eq!(win_amd.os(), BuildOs::Windows);
        assert_eq!(win_amd.kind(), Kind::Update);
        assert_eq!(win_amd.flavor(), Flavor::Amd);

        assert_eq!(asset("SHA256SUMS.txt").kind(), Kind::Sums);
        assert_eq!(asset("larp-v1.3.1-arc-rc.3-windows-arc-FULL.zip").flavor(), Flavor::Arc);

        // PortWatch packages: unlabelled win64 zips, single exes, AppImages.
        let vodka = asset("vodka-rdna-win64.zip");
        assert_eq!(vodka.kind(), Kind::Package);
        assert_eq!(vodka.os(), BuildOs::Windows);
        assert!(vodka.fit(Os::Linux, "amd") > 0, "Windows package stays usable on Linux");
        assert_eq!(asset("SlaktarnVI.AppImage").os(), BuildOs::Linux);
        assert_eq!(asset("SlaktarnVI.AppImage").kind(), Kind::Package);
        assert_eq!(asset("Tequesta-Setup-0.1.9.exe").kind(), Kind::Installer);
        assert_eq!(asset("ReVIve-AMD-dev.zip.sha256").kind(), Kind::Sums);
        assert_eq!(asset("port-gellhorn-source-0.13.1.zip").kind(), Kind::Other);
    }

    #[test]
    fn ranks_the_matching_platform_first() {
        let linux = asset("larp-x-linux-FULL.zip");
        assert_eq!(linux.os(), BuildOs::Linux);
        assert_eq!(asset("delphinium-x64.zip").os(), BuildOs::Windows);
        assert_eq!(asset("app-darwin-x64.zip").os(), BuildOs::Other);
        let windows = asset("larp-x-windows-nvidia-FULL.zip");
        assert!(linux.fit(Os::Linux, "amd") > windows.fit(Os::Linux, "amd"));
        assert!(windows.fit(Os::Windows, "nvidia") > linux.fit(Os::Windows, "nvidia"));
    }

    #[test]
    fn orders_versions() {
        assert!(version_order("v1.3.1") > version_order("v1.3.1-linux-rc.3"));
        assert!(version_order("v1.3.1-linux-rc.3") > version_order("v1.3.1-linux-rc.2"));
        assert!(version_order("v1.3.1-linux-rc.2") > version_order("v1.3.0"));
        assert!(version_order("v1.4.0-rc.1") > version_order("v1.3.9"));
    }

    #[test]
    fn parses_build_txt() {
        let dir = std::env::temp_dir().join(format!("larp-bt-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("BUILD.txt"), "LarpCity v1.3.1-linux-rc.3 - Linux/Proton [Test] (FULL)\nBranch: release/x\nCommit: 3a274a5a62e6\nlarp.exe SHA-256: ABC\n").unwrap();
        let info = build_info(&dir).unwrap();
        assert_eq!(info.tag, "v1.3.1-linux-rc.3");
        assert_eq!(info.platform, "Linux/Proton");
        assert_eq!(info.channel, "Test");
        assert_eq!(info.kind, "FULL");
        assert_eq!(info.sha256, "ABC");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_sha256sums() {
        let sums = parse_sums("abc123  larp-a-linux-FULL.zip\ndef456 *larp-b-linux-UPDATE.zip\n");
        assert_eq!(sums.len(), 2);
        assert_eq!(sums[1].0, "larp-b-linux-UPDATE.zip");
        assert_eq!(sums[0].1, "abc123");
    }
}
