//! Windows cross-builds on Linux: a portable LLVM/MinGW linker plus a local
//! Rust toolchain with the `x86_64-pc-windows-gnu` target, installed into the
//! launcher's tools folder so no root packages are needed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use crate::builds;
use crate::procs::TaskMsg;
use crate::util;
use sha2::Digest;

const LLVM_FALLBACK: &str =
    "https://github.com/mstorsjo/llvm-mingw/releases/download/20261215/llvm-mingw-20261215-ucrt-ubuntu-22.04-x86_64.tar.xz";

/// The launcher's shared tools folder (beside the builds folder).
pub fn tools_dir(st: &crate::state::State) -> PathBuf {
    st.library_dir()
        .parent()
        .map(|p| p.join("tools"))
        .unwrap_or_else(|| st.config_dir.join("tools"))
}

pub fn cross_how(install: &crate::library::Install) -> Option<String> {
    let how = match &install.layout {
        crate::library::Layout::Source { build } => build.clone(),
        _ => crate::library::source_build_marker(&install.path).unwrap_or_default(),
    };
    matches!(how.as_str(), "cargo build --release" | "cmake" | "go build" | "dotnet build").then_some(how)
}

/// Does this source tree look Windows-only (so a Linux build will not run)?
pub fn windows_only(dir: &Path) -> bool {
    for cfg in [".cargo/config.toml", ".cargo/config"] {
        if let Some(text) = util::read_text(&dir.join(cfg))
            && text.to_lowercase().contains("pc-windows")
        {
            return true;
        }
    }
    let has_cargo = dir.join("Cargo.toml").is_file();
    let has_cmake = dir.join("CMakeLists.txt").is_file();
    let mut win_scripts = 0;
    let mut sh_scripts = 0;
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".cmd") || name.ends_with(".bat") || name.ends_with(".ps1") {
                win_scripts += 1;
            } else if name.ends_with(".sh") {
                sh_scripts += 1;
            }
        }
    }
    if (has_cargo || has_cmake) && win_scripts > 0 && sh_scripts == 0 {
        return true;
    }
    if has_cmake
        && let Some(text) = util::read_text(&dir.join("CMakeLists.txt"))
    {
        let lower = text.to_lowercase();
        if (lower.contains("msvc") || lower.contains("win32")) && !lower.contains("unix") {
            return true;
        }
    }
    for readme in ["README.md", "readme.md", "README.txt"] {
        if let Some(text) = util::read_text(&dir.join(readme)) {
            let lower = text.to_lowercase();
            if (lower.contains("visual studio") || lower.contains("msvc"))
                && !lower.contains("linux")
                && !lower.contains("proton")
            {
                return true;
            }
        }
    }
    matches!(
        crate::library::source_build_marker(dir).as_deref(),
        Some("build.ps1" | "build.bat" | "build.cmd")
    )
}

/// Host tools a cross-build still needs (the Rust toolchain is provisioned).
pub fn host_missing(how: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut need = |tool: &str, ok: bool| {
        if !ok {
            out.push((tool.to_string(), crate::core::toolkit::tool_hint(tool)));
        }
    };
    match how {
        "cargo build --release" => {
            need("tar", crate::procs::which("tar").is_some());
        }
        "cmake" => {
            need("cmake", crate::procs::which("cmake").is_some());
            need("make", crate::procs::which("make").is_some() || crate::procs::which("ninja").is_some());
            need("tar", crate::procs::which("tar").is_some());
        }
        "go build" => need("go", crate::procs::which("go").is_some()),
        "dotnet build" => need("dotnet", crate::procs::which("dotnet").is_some()),
        _ => {}
    }
    out
}

pub fn needs_download(how: &str) -> bool {
    matches!(how, "cargo build --release" | "cmake")
}

fn llvm_dir(tools: &Path) -> PathBuf {
    tools.join("llvm-mingw")
}

fn llvm_ready(tools: &Path) -> bool {
    llvm_dir(tools).join("bin/x86_64-w64-mingw32-clang").is_file()
        && tools.join("crosslib/libgcc.a").is_file()
        && tools.join("crosslib/libgcc_eh.a").is_file()
}

fn rust_target_ready(tools: &Path, triple: &str) -> bool {
    if !tools.join("cargo/bin/cargo").is_file() {
        return false;
    }
    let Ok(entries) = fs::read_dir(tools.join("rustup/toolchains")) else { return false };
    entries.flatten().any(|e| {
        e.path()
            .join(format!("lib/rustlib/{triple}/lib"))
            .is_dir()
    })
}

fn rust_ready(tools: &Path) -> bool {
    rust_target_ready(tools, "x86_64-pc-windows-gnu")
}

fn rust_msvc_ready(tools: &Path) -> bool {
    rust_target_ready(tools, "x86_64-pc-windows-msvc")
}

fn xwin_bin(tools: &Path, name: &str) -> PathBuf {
    tools.join("xwin/bin").join(name)
}

fn xwin_sdk(tools: &Path) -> PathBuf {
    tools.join("xwin/sdk")
}

fn xwin_tools_ready(tools: &Path) -> bool {
    let has_tool = |name: &str| {
        xwin_bin(tools, name).exists() || crate::procs::which(name).is_some()
    };
    xwin_bin(tools, "cargo-xwin").is_file()
        && has_tool("clang-cl")
        && has_tool("lld-link")
        && xwin_sdk(tools).join(".llauncher-ready").is_file()
}

pub fn msvc_ready(tools: &Path, how: &str) -> bool {
    match how {
        "cargo build --release" => rust_msvc_ready(tools) && xwin_tools_ready(tools),
        "cmake" => xwin_tools_ready(tools),
        _ => false,
    }
}

pub fn supports_msvc(how: &str) -> bool {
    matches!(how, "cargo build --release" | "cmake")
}

pub fn ready(tools: &Path, how: &str) -> bool {
    match how {
        "cargo build --release" => rust_ready(tools) && llvm_ready(tools),
        "cmake" => llvm_ready(tools),
        "go build" | "dotnet build" => true,
        _ => false,
    }
}

fn log(tx: &Sender<TaskMsg>, line: impl Into<String>) {
    let _ = tx.send(TaskMsg::Log(line.into()));
}

fn latest_llvm_url() -> String {
    let url = "https://api.github.com/repos/mstorsjo/llvm-mingw/releases/latest";
    let Ok(resp) = ureq::get(url).header("User-Agent", "llauncher").call() else {
        return LLVM_FALLBACK.to_string();
    };
    let Ok(text) = resp.into_body().read_to_string() else {
        return LLVM_FALLBACK.to_string();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return LLVM_FALLBACK.to_string();
    };
    json.get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| {
            for asset in assets {
                let Some(name) = asset.get("name").and_then(|v| v.as_str()) else { continue };
                if name.ends_with("ucrt-ubuntu-22.04-x86_64.tar.xz")
                    && let Some(url) = asset.get("browser_download_url").and_then(|v| v.as_str())
                {
                    return Some(url.to_string());
                }
            }
            None
        })
        .unwrap_or_else(|| LLVM_FALLBACK.to_string())
}

fn find_dir_with(dir: &Path, marker: &str, depth: usize) -> Option<PathBuf> {
    if dir.join(marker).is_file() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir()
            && let Some(found) = find_dir_with(&p, marker, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

fn provision_llvm(tools: &Path, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    if llvm_ready(tools) {
        return Ok(());
    }
    let cache = tools.join("cache");
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let archive = cache.join("llvm-mingw.tar.xz");
    let url = latest_llvm_url();
    log(tx, "Downloading LLVM/MinGW cross-linker (about 80 MB)…");
    builds::download_cancellable(&url, &archive, Some(cancel), |p| {
        let _ = tx.send(TaskMsg::Progress(p.fraction * 0.45, p.stage));
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    log(tx, "Unpacking LLVM/MinGW…");
    let extract = cache.join("llvm-extract");
    let _ = fs::remove_dir_all(&extract);
    fs::create_dir_all(&extract).map_err(|e| e.to_string())?;
    let status = Command::new("tar")
        .args(["-xf", &archive.display().to_string(), "-C", &extract.display().to_string()])
        .status()
        .map_err(|e| format!("could not run tar: {e}"))?;
    if !status.success() {
        return Err("tar could not unpack the LLVM/MinGW toolchain".into());
    }
    let found = find_dir_with(&extract, "bin/x86_64-w64-mingw32-clang", 3)
        .ok_or("the LLVM/MinGW archive had no x86_64 toolchain")?;
    let dest = llvm_dir(tools);
    let _ = fs::remove_dir_all(&dest);
    fs::rename(&found, &dest).map_err(|e| format!("could not place LLVM/MinGW: {e}"))?;
    let _ = fs::remove_dir_all(&extract);
    let _ = fs::remove_file(&archive);
    // Keep only the x86_64 target to save about 350 MB.
    for unused in ["aarch64-w64-mingw32", "armv7-w64-mingw32", "i686-w64-mingw32", "generic-w64-mingw32"] {
        let _ = fs::remove_dir_all(dest.join(unused));
    }
    // Rust's windows-gnu target asks for libgcc/libgcc_eh; LLVM-MinGW ships
    // libunwind and compiler-rt, so provide the two archives it expects.
    let crosslib = tools.join("crosslib");
    fs::create_dir_all(&crosslib).map_err(|e| e.to_string())?;
    let unwind = dest.join("x86_64-w64-mingw32/lib/libunwind.a");
    if unwind.is_file() {
        fs::copy(&unwind, crosslib.join("libgcc_eh.a")).map_err(|e| e.to_string())?;
    } else {
        fs::write(crosslib.join("libgcc_eh.a"), b"").map_err(|e| e.to_string())?;
    }
    let ar = dest.join("bin/llvm-ar");
    let status = Command::new(&ar)
        .current_dir(&crosslib)
        .args(["cr", "libgcc.a"])
        .status()
        .map_err(|e| format!("could not run llvm-ar: {e}"))?;
    if !status.success() {
        fs::write(crosslib.join("libgcc.a"), b"!<arch>\n").map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn rustup_version() -> String {
    let Ok(out) = Command::new("rustc").arg("--version").output() else { return "stable".into() };
    let text = String::from_utf8_lossy(&out.stdout);
    match text.split_whitespace().nth(1) {
        Some(v) if v.starts_with(|c: char| c.is_ascii_digit()) || v == "stable" || v == "beta" || v == "nightly" => v.to_string(),
        _ => "stable".into(),
    }
}

fn provision_rust(tools: &Path, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    let rustup = tools.join("cargo/bin/rustup");
    if rustup.is_file() {
        for (triple, ready) in [
            ("x86_64-pc-windows-gnu", rust_ready(tools)),
            ("x86_64-pc-windows-msvc", rust_msvc_ready(tools)),
        ] {
            if !ready {
                log(tx, format!("Adding Rust target {triple}…"));
                let out = Command::new(&rustup)
                    .args(["target", "add", triple])
                    .env("RUSTUP_HOME", tools.join("rustup"))
                    .env("CARGO_HOME", tools.join("cargo"))
                    .output()
                    .map_err(|e| format!("could not run rustup: {e}"))?;
                if !out.status.success() {
                    return Err(format!(
                        "rustup could not add {triple}: {}",
                        String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>()
                    ));
                }
            }
        }
        if rust_ready(tools) && rust_msvc_ready(tools) {
            return Ok(());
        }
    }
    let cache = tools.join("cache");
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let init = cache.join("rustup-init");
    if !init.is_file() {
        log(tx, "Downloading rustup-init…");
        builds::download_cancellable(
            "https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init",
            &init,
            Some(cancel),
            |p| {
                let _ = tx.send(TaskMsg::Progress(0.55 + p.fraction * 0.05, p.stage));
            },
        )?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = fs::metadata(&init) {
                let mut perm = meta.permissions();
                perm.set_mode(perm.mode() | 0o755);
                let _ = fs::set_permissions(&init, perm);
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    let version = rustup_version();
    log(tx, format!("Installing a local Rust toolchain with Windows targets ({version}, about 750 MB)…"));
    let out = Command::new(&init)
        .args([
            "-y", "--profile", "minimal", "--no-modify-path",
            "--default-toolchain", &version,
            "--target", "x86_64-pc-windows-gnu",
            "--target", "x86_64-pc-windows-msvc",
        ])
        .env("RUSTUP_HOME", tools.join("rustup"))
        .env("CARGO_HOME", tools.join("cargo"))
        .output()
        .map_err(|e| format!("could not run rustup-init: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "rustup could not install the Windows Rust target: {}",
            String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>()
        ));
    }
    let _ = fs::remove_file(&init);
    if !rust_ready(tools) || !rust_msvc_ready(tools) {
        return Err("the Rust Windows targets did not appear after rustup finished".into());
    }
    Ok(())
}

fn shell_wrapper(path: &Path, body: &str) -> Result<(), String> {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

const CARGO_XWIN_URL: &str =
    "https://github.com/rust-cross/cargo-xwin/releases/download/v0.25.0/cargo-xwin-v0.25.0.x86_64-unknown-linux-musl.tar.gz";
const XWIN_URL: &str =
    "https://github.com/Jake-Shadle/xwin/releases/download/0.10.0/xwin-0.10.0-x86_64-unknown-linux-musl.tar.gz";

fn fetch_tarball(url: &str, dest: &Path, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    if dest.is_file() {
        return Ok(());
    }
    let sha_url = format!("{url}.sha256");
    let expected = ureq::get(&sha_url)
        .header("User-Agent", "llauncher")
        .call()
        .ok()
        .and_then(|r| r.into_body().read_to_string().ok())
        .and_then(|t| t.split_whitespace().next().map(str::to_string));
    builds::download_cancellable(url, dest, Some(cancel), |p| {
        let _ = tx.send(TaskMsg::Progress(p.fraction * 0.5, p.stage));
    })?;
    if let Some(expected) = expected {
        let bytes = fs::read(dest).map_err(|e| e.to_string())?;
        let digest = sha2::Sha256::digest(&bytes);
        let got = digest.iter().map(|b| format!("{b:02x}")).collect::<String>();
        if !got.eq_ignore_ascii_case(&expected) {
            let _ = fs::remove_file(dest);
            return Err(format!("checksum mismatch for {url}: got {got}, expected {expected}"));
        }
    }
    Ok(())
}

fn extract_binary(tar: &Path, out_dir: &Path, name: &str) -> Result<PathBuf, String> {
    let temp = out_dir.join(".extract");
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let status = Command::new("tar")
        .args(["-xzf", &tar.display().to_string(), "-C", &temp.display().to_string()])
        .status()
        .map_err(|e| format!("tar failed: {e}"))?;
    if !status.success() {
        return Err("tar could not unpack the tool archive".into());
    }
    let found = find_dir_with(&temp, name, 4).ok_or_else(|| format!("{name} not found in archive"))?;
    let dest = out_dir.join(name);
    fs::copy(found.join(name), &dest).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    let _ = fs::remove_dir_all(&temp);
    Ok(dest)
}

fn ensure_msvc_wrappers(tools: &Path) -> Result<(), String> {
    let bin = tools.join("xwin/bin");
    fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let mingw = llvm_dir(tools).join("bin");
    if !xwin_bin(tools, "clang-cl").exists() {
        if crate::procs::which("clang-cl").is_some() {
            let _ = fs::remove_file(xwin_bin(tools, "clang-cl"));
        } else if mingw.join("clang").is_file() {
            shell_wrapper(
                &xwin_bin(tools, "clang-cl"),
                &format!("exec \"{}\" --driver-mode=cl \"$@\"", mingw.join("clang").display()),
            )?;
        } else {
            return Err("clang-cl is needed for MSVC cross-builds; install clang".into());
        }
    }
    if !xwin_bin(tools, "lld-link").exists() {
        if crate::procs::which("lld-link").is_some() {
            let _ = fs::remove_file(xwin_bin(tools, "lld-link"));
        } else if mingw.join("lld-link").is_file() {
            shell_wrapper(&xwin_bin(tools, "lld-link"), &format!("exec \"{}\" \"$@\"", mingw.join("lld-link").display()))?;
        } else if mingw.join("lld").is_file() {
            shell_wrapper(&xwin_bin(tools, "lld-link"), &format!("exec \"{}\" -flavor link \"$@\"", mingw.join("lld").display()))?;
        } else {
            return Err("lld-link is needed for MSVC cross-builds; install lld".into());
        }
    }
    if !xwin_bin(tools, "llvm-lib").exists() && mingw.join("llvm-lib").is_file() {
        shell_wrapper(&xwin_bin(tools, "llvm-lib"), &format!("exec \"{}\" \"$@\"", mingw.join("llvm-lib").display()))?;
    }
    if !xwin_bin(tools, "llvm-rc").exists() && mingw.join("llvm-rc").is_file() {
        shell_wrapper(&xwin_bin(tools, "llvm-rc"), &format!("exec \"{}\" \"$@\"", mingw.join("llvm-rc").display()))?;
    }
    Ok(())
}

fn provision_xwin(tools: &Path, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    if xwin_tools_ready(tools) && rust_msvc_ready(tools) {
        return Ok(());
    }
    provision_llvm(tools, tx, cancel)?;
    provision_rust(tools, tx, cancel)?;
    let cache = tools.join("cache");
    let bin = tools.join("xwin/bin");
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    log(tx, "Downloading cargo-xwin and xwin tools (about 8 MB)…");
    let cx = cache.join("cargo-xwin.tar.gz");
    let xw = cache.join("xwin.tar.gz");
    fetch_tarball(CARGO_XWIN_URL, &cx, tx, cancel)?;
    fetch_tarball(XWIN_URL, &xw, tx, cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    extract_binary(&cx, &bin, "cargo-xwin")?;
    extract_binary(&xw, &bin, "xwin")?;
    ensure_msvc_wrappers(tools)?;
    if !xwin_sdk(tools).join(".llauncher-ready").is_file() {
        log(tx, "Downloading Microsoft CRT and Windows SDK (about 250 MB)…");
        let status = Command::new(xwin_bin(tools, "xwin"))
            .args(["--accept-license", "--cache-dir"])
            .arg(tools.join("xwin/cache"))
            .arg("splat")
            .arg("--output")
            .arg(xwin_sdk(tools))
            .status()
            .map_err(|e| format!("could not run xwin: {e}"))?;
        if !status.success() {
            return Err("xwin could not download/extract the Windows SDK".into());
        }
        let _ = fs::write(xwin_sdk(tools).join(".llauncher-ready"), "ok");
    }
    let _ = fs::remove_file(&cx);
    let _ = fs::remove_file(&xw);
    Ok(())
}

pub fn provision_msvc(tools: &Path, how: &str, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    provision_xwin(tools, tx, cancel)?;
    let _ = how;
    Ok(())
}

pub fn provision(tools: &Path, how: &str, tx: &Sender<TaskMsg>, cancel: &AtomicBool) -> Result<(), String> {
    fs::create_dir_all(tools).map_err(|e| e.to_string())?;
    if matches!(how, "cargo build --release" | "cmake") {
        provision_llvm(tools, tx, cancel)?;
    }
    if how == "cargo build --release" {
        provision_rust(tools, tx, cancel)?;
    }
    Ok(())
}

/// The cross-build command for a source checkout.
pub fn cross_command(tools: &Path, install: &crate::library::Install, how: &str) -> Result<Command, String> {
    let dir = &install.path;
    match how {
        "cargo build --release" => {
            if !rust_ready(tools) || !llvm_ready(tools) {
                return Err("the Windows cross-build tools are not installed yet".into());
            }
            let bin = llvm_dir(tools).join("bin");
            let cargo = tools.join("cargo/bin/cargo");
            let mut cmd = Command::new(cargo);
            cmd.args(["build", "--release", "--target", "x86_64-pc-windows-gnu"]);
            cmd.current_dir(dir);
            cmd.env("RUSTUP_HOME", tools.join("rustup"))
                .env("CARGO_HOME", tools.join("cargo"))
                .env("CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER", bin.join("x86_64-w64-mingw32-clang"))
                .env("CC_x86_64_pc_windows_gnu", bin.join("x86_64-w64-mingw32-clang"))
                .env("CXX_x86_64_pc_windows_gnu", bin.join("x86_64-w64-mingw32-clang++"))
                .env("AR_x86_64_pc_windows_gnu", bin.join("llvm-ar"))
                .env("LIBRARY_PATH", tools.join("crosslib"));
            let old = std::env::var_os("PATH").unwrap_or_default();
            let mut paths = vec![bin, tools.join("cargo/bin")];
            paths.extend(std::env::split_paths(&old));
            if let Ok(joined) = std::env::join_paths(paths) {
                cmd.env("PATH", joined);
            }
            Ok(cmd)
        }
        "cmake" => {
            if !llvm_ready(tools) {
                return Err("the LLVM/MinGW cross-linker is not installed yet".into());
            }
            let bin = llvm_dir(tools).join("bin");
            let root = llvm_dir(tools).join("x86_64-w64-mingw32");
            let tc = tools.join("llvm-mingw.cmake");
            let text = format!(
                "set(CMAKE_SYSTEM_NAME Windows)\nset(CMAKE_C_COMPILER \"{}\")\nset(CMAKE_CXX_COMPILER \"{}\")\nset(CMAKE_RC_COMPILER \"{}\")\nset(CMAKE_FIND_ROOT_PATH \"{}\")\nset(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)\nset(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)\nset(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)\n",
                bin.join("x86_64-w64-mingw32-clang").display(),
                bin.join("x86_64-w64-mingw32-clang++").display(),
                bin.join("x86_64-w64-mingw32-windres").display(),
                root.display()
            );
            util::write_text(&tc, &text).map_err(|e| e.to_string())?;
            let line = format!(
                "cmake -S . -B build-cross -DCMAKE_TOOLCHAIN_FILE=\"{}\" && cmake --build build-cross",
                tc.display()
            );
            let mut cmd = Command::new("sh");
            cmd.args(["-c", &line]).current_dir(dir);
            let old = std::env::var_os("PATH").unwrap_or_default();
            let mut paths = vec![bin];
            paths.extend(std::env::split_paths(&old));
            if let Ok(joined) = std::env::join_paths(paths) {
                cmd.env("PATH", joined);
            }
            Ok(cmd)
        }
        "go build" => {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", "mkdir -p build && go build -o build/app.exe ."])
                .current_dir(dir)
                .env("GOOS", "windows")
                .env("GOARCH", "amd64");
            Ok(cmd)
        }
        "dotnet build" => {
            let mut cmd = Command::new("dotnet");
            cmd.args(["publish", "-c", "Release", "-r", "win-x64", "--self-contained", "false", "-o", "publish"])
                .current_dir(dir);
            Ok(cmd)
        }
        _ => Err(format!("no Windows cross-build for {how}")),
    }
}

/// The MSVC cross-build command (cargo-xwin / CMake + clang-cl) for repos
/// that need the real Windows SDK and MSVC C runtime.
pub fn msvc_cross_command(tools: &Path, install: &crate::library::Install, how: &str) -> Result<Command, String> {
    let dir = &install.path;
    let bin = tools.join("xwin/bin");
    let mingw_bin = llvm_dir(tools).join("bin");
    let mut path_dirs = vec![bin.clone(), mingw_bin.clone(), tools.join("cargo/bin")];
    if let Some(old) = std::env::var_os("PATH") {
        path_dirs.extend(std::env::split_paths(&old));
    }
    let path = std::env::join_paths(path_dirs).map_err(|e| e.to_string())?;
    match how {
        "cargo build --release" => {
            if !msvc_ready(tools, how) {
                return Err("the MSVC cross-build tools are not installed yet".into());
            }
            let mut cmd = Command::new(tools.join("cargo/bin/cargo"));
            cmd.args(["xwin", "build", "--release", "--target", "x86_64-pc-windows-msvc"]);
            cmd.current_dir(dir)
                .env("RUSTUP_HOME", tools.join("rustup"))
                .env("CARGO_HOME", tools.join("cargo"))
                .env("XWIN_CACHE_DIR", tools.join("xwin/cache"))
                .env("XWIN_ACCEPT_LICENSE", "1")
                .env("XWIN_ARCH", "x86_64")
                .env("PATH", path);
            Ok(cmd)
        }
        "cmake" => {
            if !xwin_tools_ready(tools) {
                return Err("the MSVC cross-build tools are not installed yet".into());
            }
            let sdk = xwin_sdk(tools);
            let pick = |name: &str| -> String {
                if crate::procs::which(name).is_some() {
                    name.to_string()
                } else {
                    bin.join(name).display().to_string()
                }
            };
            let clang_cl = pick("clang-cl");
            let lld_link = pick("lld-link");
            let llvm_lib = pick("llvm-lib");
            let llvm_rc = pick("llvm-rc");
            let includes = format!(
                "-imsvc \"{}/crt/include\" -imsvc \"{}/sdk/include/ucrt\" -imsvc \"{}/sdk/include/um\" -imsvc \"{}/sdk/include/shared\"",
                sdk.display(), sdk.display(), sdk.display(), sdk.display()
            );
            let libs = format!(
                "/libpath:\"{}/crt/lib/x86_64\" /libpath:\"{}/sdk/lib/um/x86_64\" /libpath:\"{}/sdk/lib/ucrt/x86_64\"",
                sdk.display(), sdk.display(), sdk.display()
            );
            let tc = tools.join("xwin-msvc.cmake");
            let text = format!(
                "set(CMAKE_SYSTEM_NAME Windows)\nset(CMAKE_SYSTEM_PROCESSOR AMD64)\nset(CMAKE_C_COMPILER \"{}\")\nset(CMAKE_CXX_COMPILER \"{}\")\nset(CMAKE_LINKER \"{}\")\nset(CMAKE_AR \"{}\")\nset(CMAKE_RC_COMPILER \"{}\")\nset(CMAKE_C_FLAGS_INIT \"{includes}\")\nset(CMAKE_CXX_FLAGS_INIT \"{includes}\")\nset(CMAKE_EXE_LINKER_FLAGS_INIT \"{libs}\")\nset(CMAKE_SHARED_LINKER_FLAGS_INIT \"{libs}\")\nset(CMAKE_MODULE_LINKER_FLAGS_INIT \"{libs}\")\n",
                clang_cl, clang_cl, lld_link, llvm_lib, llvm_rc
            );
            util::write_text(&tc, &text).map_err(|e| e.to_string())?;
            let line = format!(
                "cmake -S . -B build-cross-msvc -DCMAKE_TOOLCHAIN_FILE=\"{}\" && cmake --build build-cross-msvc",
                tc.display()
            );
            let mut cmd = Command::new("sh");
            cmd.args(["-c", &line]).current_dir(dir).env("PATH", path);
            Ok(cmd)
        }
        _ => Err(format!("no MSVC cross-build for {how}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_windows_only_sources() {
        let base = std::env::temp_dir().join(format!("llauncher-cross-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join(".cargo")).unwrap();
        fs::write(base.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        fs::write(base.join("Play-Demo.cmd"), "@echo off\n").unwrap();
        assert!(windows_only(&base));
        fs::write(base.join("run.sh"), "#!/bin/sh\n").unwrap();
        // A repo with a Linux helper script still has the Windows config.
        fs::write(base.join(".cargo/config.toml"), "[target.x86_64-pc-windows-msvc]\n").unwrap();
        assert!(windows_only(&base));
        let other = base.join("other");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        assert!(!windows_only(&other));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    #[ignore]
    fn provisions_and_cross_builds_a_rust_windows_exe() {
        let base = std::env::temp_dir().join("llauncher-cross-e2e");
        let _ = fs::remove_dir_all(&base);
        let tools = base.join("tools");
        let app = base.join("app");
        fs::create_dir_all(app.join("src")).unwrap();
        fs::write(app.join("Cargo.toml"), "[package]\nname=\"hello\"\nversion=\"0.1.0\"\nedition=\"2021\"\n").unwrap();
        fs::write(app.join("src/main.rs"), "fn main(){println!(\"hi\");}\n").unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let cancel = AtomicBool::new(false);
        provision(&tools, "cargo build --release", &tx, &cancel).unwrap();
        let install = crate::library::Install {
            id: "hello".into(),
            source: "x".into(),
            name: "hello".into(),
            kind: crate::library::InstallKind::Clone { branch: String::new() },
            path: app.clone(),
            layout: crate::library::Layout::Source { build: "cargo build --release".into() },
            added: 0,
            command: String::new(),
            env: String::new(),
            version: "0".into(),
            isolation: crate::library::Isolation::Caches,
            profile: None,
            proton: String::new(),
            wrapper: String::new(),
            pre_launch: String::new(),
            post_launch: String::new(),
        };
        let mut cmd = cross_command(&tools, &install, "cargo build --release").unwrap();
        let status = cmd.status().unwrap();
        assert!(status.success());
        let layout = crate::library::detect_layout(&app);
        assert!(matches!(layout, crate::library::Layout::Exe { .. }), "{layout:?}");
        // Second stage: MSVC ABI through cargo-xwin + the Windows SDK.
        provision_msvc(&tools, "cargo build --release", &tx, &cancel).unwrap();
        let mut msvc = msvc_cross_command(&tools, &install, "cargo build --release").unwrap();
        assert!(msvc.status().unwrap().success(), "MSVC cross-build failed");
        let layout = crate::library::detect_layout(&app);
        assert!(matches!(layout, crate::library::Layout::Exe { .. }), "{layout:?}");
        let _ = fs::remove_dir_all(&base);
    }
}
