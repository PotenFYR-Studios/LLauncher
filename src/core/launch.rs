//! Turning the chosen profile into a real command line, plus the pre-flight
//! checks shown before a launch.

use std::path::PathBuf;

use crate::envcfg::EnvFile;
use crate::platform::{self, Os};
use crate::procs;
use crate::state::State;
use crate::util;

pub struct LaunchPlan {
    pub program: String,
    pub args: Vec<String>,
    pub envs: Vec<(String, String)>,
    pub dir: Option<PathBuf>,
    pub summary: String,
}

impl LaunchPlan {
    pub fn command_preview(&self) -> String {
        let mut text = self.program.clone();
        for arg in &self.args {
            text.push(' ');
            if arg.contains(' ') {
                text.push('"');
                text.push_str(arg);
                text.push('"');
            } else {
                text.push_str(arg);
            }
        }
        text
    }
}

pub struct Check {
    pub label: String,
    pub ok: bool,
    pub detail: String,
    /// Shown when the check fails: what to do about it.
    pub hint: String,
}

pub fn base_env(state: &State, env: &EnvFile) -> Vec<(String, String)> {
    let active = state.library.active_install().cloned();
    let generic = active.as_ref().is_some_and(|i| i.layout != crate::library::Layout::Larp);
    let caps = active
        .as_ref()
        .filter(|_| generic)
        .map(|i| crate::buildcfg::scan(&i.path, Some(i.layout.clone()), &i.name));
    let supported = |key: &str| {
        if !generic {
            return true;
        }
        caps.as_ref().map(|c| !c.scanned || c.supports(key) || key.starts_with("LARP_LINUX_")).unwrap_or(true)
    };
    let data = match &active {
        Some(i) if generic => state.generic_data_dir(i),
        _ => state.data_dir(),
    };
    let cache = state.cache_dir();
    let prefix = match &active {
        Some(i) if generic => state.generic_prefix_dir(i),
        _ => data.join("pfx"),
    };
    let uses_overlay = !generic || caps.as_ref().map(|c| !c.scanned || c.supports("LARP_LINUX_CONFIG")).unwrap_or(true);
    let mut out: Vec<(String, String)> = Vec::new();

    if uses_overlay {
        out.push(("LARP_LINUX_CONFIG".into(), state.linux_env.display().to_string()));
    }
    out.push(("LARP_LINUX_DATA".into(), data.display().to_string()));
    out.push(("LARP_LINUX_CACHE".into(), cache.display().to_string()));
    out.push(("WINEPREFIX".into(), prefix.display().to_string()));
    if let Some(game) = state.game_exe() {
        out.push(("LARP_GAME_EXE".into(), game.display().to_string()));
    }
    if state.os == Os::Linux {
        let proton = match state.library.active_install() {
            Some(i) if !i.proton.trim().is_empty() => i.proton.trim().to_string(),
            _ => state.prefs.linux_proton.trim().to_string(),
        };
        if !proton.is_empty() {
            out.push(("PROTONPATH".into(), util::expand_path(&proton).display().to_string()));
        } else if generic
            && let Some(found) = state.proton_path() {
                out.push(("PROTONPATH".into(), found.display().to_string()));
            }
    }
    for (key, value) in env.environment() {
        // The variables above are resolved by the launcher itself; a stale value
        // in the file must not win over the account/portable paths.
        if matches!(
            key.as_str(),
            "LARP_LINUX_DATA"
                | "LARP_LINUX_CACHE"
                | "WINEPREFIX"
                | "LARP_LINUX_CONFIG"
                | "LARP_GAME_EXE"
        ) {
            continue;
        }
        if !supported(&key) {
            continue;
        }
        out.push((key, value));
    }
    // The launcher profile has the last word, but only variables the active
    // build actually reads are passed to it.
    let overrides: Vec<(String, String)> = state
        .prefs
        .overrides
        .iter()
        .filter(|(k, _)| supported(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (key, value) in &overrides {
        out.retain(|(k, _)| k != key);
        out.push((key.clone(), value.clone()));
    }
    // run.sh sources LARP_LINUX_CONFIG after this environment is set, which
    // would put the file's own values back. Point it at an overlay instead:
    // the user's file followed by the profile. The user's file is not changed.
    if uses_overlay && state.os == Os::Linux && !overrides.is_empty() {
        let effective: std::collections::BTreeMap<String, String> = overrides.into_iter().collect();
        match crate::profile::write_overlay(env, &effective) {
            Ok(path) => {
                if let Some(slot) = out.iter_mut().find(|(k, _)| k == "LARP_LINUX_CONFIG") {
                    slot.1 = path.display().to_string();
                }
            }
            Err(err) => log::warn!("could not write the launch overlay: {err}"),
        }
    }
    out
}

pub fn plan(state: &State, env: &EnvFile) -> Result<LaunchPlan, String> {
    let game = state.game_exe().ok_or_else(|| {
        "No game executable chosen. Set it on the Play tab (game_scarlett_master.exe).".to_string()
    })?;
    if !game.is_file() {
        return Err(format!("game executable not found: {}", game.display()));
    }
    let mut extra_args: Vec<String> = Vec::new();
    let console = state.prefs.console.trim();
    if console == "series-s" || console == "series-x" {
        extra_args.push("--console".into());
        extra_args.push(console.to_string());
    }
    if !state.prefs.stream_budget.trim().is_empty() {
        extra_args.push("--stream-budget".into());
        extra_args.push(state.prefs.stream_budget.trim().to_string());
    }
    if !state.prefs.card_budget.trim().is_empty() {
        extra_args.push("--card-budget".into());
        extra_args.push(state.prefs.card_budget.trim().to_string());
    }
    let tail: Vec<String> = state
        .prefs
        .extra_args
        .split_whitespace()
        .map(str::to_string)
        .collect();

    let envs = base_env(state, env);
    match state.os {
        Os::Linux => {
            let script = state.run_script();
            if !script.exists() {
                return Err(format!("linux/run.sh not found at {}", script.display()));
            }
            let mut args = vec![script.display().to_string()];
            args.push(game.display().to_string());
            args.extend(extra_args);
            if !tail.is_empty() {
                args.push("--".into());
                args.extend(tail);
            }
            Ok(LaunchPlan {
                program: "bash".into(),
                args,
                envs,
                dir: Some(state.root.clone()),
                summary: "larp.exe through Proton (umu-run)".into(),
            })
        }
        Os::Windows => {
            let larp = state.larp_exe();
            if !larp.exists() {
                return Err(format!("larp.exe not found at {}", larp.display()));
            }
            let mut args = vec![
                "run".to_string(),
                game.display().to_string(),
                "--execute".to_string(),
            ];
            args.extend(extra_args);
            if !tail.is_empty() {
                args.push("--".into());
                args.extend(tail);
            }
            let mut envs = envs;
            envs.push((
                "LARP_DATA_DIR".into(),
                state.data_dir().join("data").display().to_string(),
            ));
            envs.push(("LARP_CACHE_DIR".into(), state.cache_dir().display().to_string()));
            if let Some(dir) = game.parent() {
                envs.push(("LARP_GAME_DIR".into(), dir.display().to_string()));
            }
            Ok(LaunchPlan {
                program: larp.display().to_string(),
                args,
                envs,
                dir: Some(state.root.clone()),
                summary: "larp.exe natively on Windows".into(),
            })
        }
        Os::Other => Err("larp needs Windows or Linux/Proton; this platform is not supported.".into()),
    }
}

/// The Proton folder for a build: its own override, else the launcher default.
pub fn proton_for(state: &State, install: Option<&crate::library::Install>) -> Option<PathBuf> {
    let raw = match install {
        Some(i) => i.proton.trim().to_string(),
        None => state.library.active_install().map(|i| i.proton.trim().to_string()).unwrap_or_default(),
    };
    if !raw.is_empty() {
        let p = util::expand_path(&raw);
        if p.is_dir() {
            return Some(p);
        }
    }
    state.proton_path()
}

/// Wrap a planned command with a prefix such as `gamemoderun mangohud`.
pub fn apply_wrapper(mut plan: LaunchPlan, wrapper: &str) -> LaunchPlan {
    let mut tokens = shell_words(wrapper);
    if tokens.is_empty() {
        return plan;
    }
    let original = std::mem::replace(&mut plan.program, tokens.remove(0));
    let mut args = tokens;
    args.push(original);
    args.extend(std::mem::take(&mut plan.args));
    plan.args = args;
    plan
}

/// A plan for one of larp.exe's own subcommands (`translate`, `recommend`,
/// `zip-logs`, `config`), which on Linux must run inside the same Proton prefix.
pub fn plan_larp_command(state: &State, env: &EnvFile, sub: &[String]) -> Result<LaunchPlan, String> {
    let larp = state.larp_exe();
    if !larp.exists() {
        return Err(format!("larp.exe not found at {}", larp.display()));
    }
    let envs = base_env(state, env);
    match state.os {
        Os::Linux => {
            let proton = proton_for(state, None)
                .ok_or_else(|| "No Proton found. Install GE-Proton or set a Proton path.".to_string())?;
            if procs::which("umu-run").is_none() {
                return Err("umu-run is not installed (package: umu-launcher).".into());
            }
            let mut envs = envs;
            envs.push(("GAMEID".into(), "umu-default".into()));
            envs.push(("PROTONPATH".into(), proton.display().to_string()));
            let mut args = vec![larp.display().to_string()];
            args.extend(sub.iter().cloned());
            Ok(LaunchPlan {
                program: "umu-run".into(),
                args,
                envs,
                dir: Some(state.root.clone()),
                summary: "larp.exe subcommand through Proton".into(),
            })
        }
        Os::Windows => Ok(LaunchPlan {
            program: larp.display().to_string(),
            args: sub.to_vec(),
            envs,
            dir: Some(state.root.clone()),
            summary: "larp.exe subcommand".into(),
        }),
        Os::Other => Err("unsupported platform".into()),
    }
}

pub fn preflight(state: &State, env: &EnvFile) -> Vec<Check> {
    let mut checks = Vec::new();
    let mut push = |label: &str, ok: bool, detail: String, hint: &str| {
        checks.push(Check {
            label: label.to_string(),
            ok,
            detail,
            hint: hint.to_string(),
        });
    };

    match state.game_exe() {
        Some(path) => push("Game executable", true, procs::home_relative(&path), ""),
        None => push(
            "Game executable",
            false,
            "not set".into(),
            "Choose game_scarlett_master.exe on the Play tab.",
        ),
    }

    // A build that is not in the Larp layout has its own program (script,
    // AppImage or Windows exe) and does not need larp.exe or linux/run.sh.
    if let Some(install) = state.library.active_install().filter(|i| i.layout != crate::library::Layout::Larp) {
        use crate::library::Layout;
        let detail_of = |p: std::path::PathBuf| procs::home_relative(&p);
        match &install.layout {
            Layout::Script { script } => {
                let path = install.path.join(script);
                push("Start script", path.is_file(), detail_of(path), "Set a start command in Library → Builds → Launch settings.");
            }
            Layout::Exe { exe } => {
                let path = install.path.join(exe);
                push("Program", path.is_file(), detail_of(path), "Reinstall the package or set a start command in Library → Builds → Launch settings.");
            }
            Layout::Native { file } => {
                let path = install.path.join(file);
                push("Program", path.is_file(), detail_of(path), "Reinstall the package or set a start command in Library → Builds → Launch settings.");
            }
            Layout::Source { build } => {
                push("Start program", false, format!("source code, build with {build}"), "Build it from Library → Builds, or set a start command.");
            }
            Layout::Unknown => {
                push("Start program", false, "not detected".into(), "Set a start command in Library → Builds → Launch settings.");
            }
            Layout::Larp => {}
        }
        if state.os == Os::Linux && matches!(install.layout, Layout::Exe { .. }) {
            let umu = procs::which("umu-run").is_some();
            push("umu-launcher", umu, if umu { "umu-run found".into() } else { "missing".into() }, "Install umu-launcher (Arch: pacman -S umu-launcher).");
            match state.proton_path() {
                Some(p) => push("Proton", true, procs::home_relative(&p), ""),
                None => push("Proton", false, "no Proton found".into(), "Install GE-Proton 11-17+ or Proton Experimental through Steam."),
            }
        }
        let notes: Vec<String> = env
            .shadowed("LARP_GAME_EXE")
            .then(|| "LARP_GAME_EXE is set in the config file".to_string())
            .into_iter()
            .collect();
        for note in notes {
            push("Config", true, note, "");
        }
        return checks;
    }

    let larp = state.larp_exe();
    push(
        "larp.exe",
        larp.is_file(),
        procs::home_relative(&larp),
        "Install a build from the Updates tab (or build it with linux/build.sh).",
    );

    match state.os {
        Os::Linux => {
            push(
                "linux/run.sh",
                state.run_script().is_file(),
                procs::home_relative(&state.run_script()),
                if state.larp_exe().is_file() {
                    "A Windows-only package: Play copies linux/ from another installed Larp build (install the LarpCity Linux build once if you have none)."
                } else {
                    "Use a FULL Linux package; UPDATE packages only go over a FULL install."
                },
            );
            let umu = procs::which("umu-run").is_some();
            push(
                "umu-launcher",
                umu,
                if umu { "umu-run found".into() } else { "missing".into() },
                "Install umu-launcher (Arch: pacman -S umu-launcher).",
            );
            match state.proton_path() {
                Some(p) => push("Proton", true, procs::home_relative(&p), ""),
                None => push(
                    "Proton",
                    false,
                    "no Proton found".into(),
                    "Install GE-Proton 11-17+ or Proton Experimental through Steam.",
                ),
            }
            let prefix = state.data_dir().join("pfx");
            let prefix_ok = prefix.join("system.reg").is_file();
            push(
                "Proton prefix",
                prefix_ok,
                procs::home_relative(&prefix),
                "Run linux/setup.sh once (Tools > Run setup).",
            );
            let d3d = prefix
                .join("drive_c")
                .join("windows")
                .join("system32")
                .join("d3dcompiler_47.dll");
            push(
                "Native d3dcompiler_47",
                d3d.is_file(),
                if d3d.is_file() { "installed".into() } else { "built-in only".into() },
                "Run linux/setup.sh; host ray tracing needs Microsoft's DLL.",
            );
            let fsr_dir = state.data_dir().join("fsr");
            let fsr = fsr_dir.join("amd_fidelityfx_loader_dx12.dll").is_file()
                || state.root.join("bin").join("fsr").join("amd_fidelityfx_loader_dx12.dll").is_file();
            push(
                "FidelityFX (FSR)",
                fsr,
                if fsr { "DLLs present".into() } else { "not found".into() },
                "A FULL package ships bin/fsr; setup.sh can also fetch it.",
            );
            let shaders = state.shader_replace_dir();
            push(
                "Shader replacements",
                shaders.is_dir(),
                procs::home_relative(&shaders),
                "FULL packages include bin/shader-replace.",
            );
        }
        Os::Windows => {
            let d3d = std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
                .join("System32")
                .join("d3dcompiler_47.dll");
            push(
                "d3dcompiler_47",
                d3d.is_file(),
                if d3d.is_file() { "present".into() } else { "missing".into() },
                "Install the DirectX End-User Runtime, or copy the DLL beside larp.exe.",
            );
            let fsr = state.root.join("bin").join("fsr").join("amd_fidelityfx_loader_dx12.dll").is_file();
            push(
                "FidelityFX (FSR)",
                fsr,
                if fsr { "DLLs present".into() } else { "not found".into() },
                "Use a FULL package; it ships bin/fsr.",
            );
        }
        Os::Other => {}
    }

    let notes: Vec<String> = env
        .shadowed("LARP_GAME_EXE")
        .then(|| "LARP_GAME_EXE is set in the config file".to_string())
        .into_iter()
        .collect();
    for note in notes {
        push("Config", true, note, "");
    }

    checks
}

/// A plan for a build that is not in the Larp layout: its own script, a
/// Windows executable (through Proton on Linux) or a Linux-native program.
/// The game path is passed as the first argument and in common variables.
pub fn plan_generic(
    state: &State,
    env: &EnvFile,
    install: &crate::library::Install,
) -> Result<LaunchPlan, String> {
    use crate::library::Layout;
    let game = state.game_exe();
    let mut envs = base_env(state, env);
    let caps = crate::buildcfg::scan(&install.path, Some(install.layout.clone()), &install.name);
    let data_root = if install.layout == Layout::Larp {
        state.data_dir()
    } else {
        state.generic_data_dir(install)
    };
    let cache_root = state.build_cache_dir(install);
    set_default_env(&mut envs, "LARP_DATA_DIR", data_root.join("data").display().to_string());
    set_default_env(&mut envs, "LARP_CACHE_DIR", cache_root.display().to_string());
    if let Some(game) = &game {
        // Populate every game-path variable the build's scripts/binaries read,
        // not just the Larp names: forks name them VICTORY_GAME_EXE, GTA_EXE…
        let mut exe_keys: Vec<String> = ["GAME_EXE", "VICTORY_GAME_EXE", "GTA_EXE"].iter().map(|s| s.to_string()).collect();
        let mut dir_keys: Vec<String> = ["GAME_DIR", "LARP_GAME_DIR", "VICTORY_GAME_DIR"].iter().map(|s| s.to_string()).collect();
        for key in &caps.keys {
            if key == "GAME_EXE" || key == "GTA_EXE" || key.ends_with("_GAME_EXE") {
                if !exe_keys.contains(key) {
                    exe_keys.push(key.clone());
                }
            } else if key == "GAME_DIR" || key.ends_with("_GAME_DIR") {
                if !dir_keys.contains(key) {
                    dir_keys.push(key.clone());
                }
            }
        }
        for key in exe_keys {
            if !envs.iter().any(|(k, _)| *k == key) {
                envs.push((key, game.display().to_string()));
            }
        }
        if let Some(dir) = game.parent() {
            for key in dir_keys {
                if !envs.iter().any(|(k, _)| *k == key) {
                    envs.push((key, dir.display().to_string()));
                }
            }
        }
    }
    for line in install.env.lines() {
        if let Some((k, v)) = line.trim().trim_start_matches("export ").split_once('=') {
            let k = k.trim();
            if !k.is_empty() && !k.starts_with('#') {
                envs.push((k.to_string(), v.trim().trim_matches('"').to_string()));
            }
        }
    }
    let dir = install.path.clone();
    let game_arg = game.as_ref().map(|g| g.display().to_string());

    // A user command wins: "{game}" and "{dir}" are substituted.
    if !install.command.trim().is_empty() {
        let mut parts = shell_words(&install.command);
        if parts.is_empty() {
            return Err("the custom command is empty".into());
        }
        for p in &mut parts {
            *p = p
                .replace("{game}", game_arg.as_deref().unwrap_or(""))
                .replace("{dir}", &dir.display().to_string());
        }
        let program = parts.remove(0);
        return Ok(LaunchPlan { program, args: parts, envs, dir: Some(dir), summary: "custom command".into() });
    }

    match &install.layout {
        Layout::Script { script } => {
            let path = dir.join(script);
            if !path.is_file() {
                return Err(format!("start script not found: {}", path.display()));
            }
            let lower = script.to_lowercase();
            let (program, mut args) = if lower.ends_with(".ps1") {
                let shell = if state.os == Os::Windows { "powershell" } else { "pwsh" };
                if state.os != Os::Windows && procs::which(shell).is_none() {
                    return Err(format!("{script} is a PowerShell script; install pwsh or set a custom start command in Launch settings."));
                }
                (shell.to_string(), vec!["-NoProfile".into(), "-ExecutionPolicy".into(), "Bypass".into(), "-File".into(), path.display().to_string()])
            } else if lower.ends_with(".bat") || lower.ends_with(".cmd") {
                if state.os != Os::Windows {
                    return Err(format!("{script} is a Windows batch script; set a custom start command in Launch settings."));
                }
                ("cmd".to_string(), vec!["/C".into(), path.display().to_string()])
            } else {
                ("bash".to_string(), vec![path.display().to_string()])
            };
            if let Some(g) = &game_arg
                && state.prefs.pass_game_arg {
                    args.push(g.clone());
                }
            // Wrapper scripts that take runtime options after a `--` separator
            // (LarpCity/VODKA-style run.sh) get the console/budget/extra options
            // the same way the Larp plan does.
            let script_text = std::fs::read_to_string(&path).unwrap_or_default();
            let takes_run_options = script_text.contains("--print-env")
                || script_text.contains("--dry-run")
                || script_text.contains("--execute");
            if takes_run_options && lower.ends_with(".sh") {
                let tail = run_option_args(state);
                if !tail.is_empty() {
                    args.push("--".into());
                    args.extend(tail);
                }
            }
            let script_dir = path.parent().map(|p| p.to_path_buf()).unwrap_or(dir);
            Ok(LaunchPlan { program, args, envs, dir: Some(script_dir), summary: format!("{script} of {}", install.name) })
        }
        Layout::Exe { exe } => {
            let path = dir.join(exe);
            if !path.is_file() {
                return Err(format!("program not found: {}", path.display()));
            }
            let game = game_arg.ok_or("No game executable chosen. Set it on the Play tab.")?;
            // Larp-family builds (Larp, VIctory, Vodka, Tequesta, …) use
            // `program run <game> --execute`; older/simple ones take just the game.
            let cli = has_execute_cli(&path);
            if dir.join("fsr").is_dir() {
                set_default_env(&mut envs, "LARP_FSR_PATH", dir.join("fsr").display().to_string());
            }
            match state.os {
                Os::Windows => {
                    let mut args = Vec::new();
                    if cli {
                        args.push("run".into());
                    }
                    args.push(game);
                    if cli {
                        args.push("--execute".into());
                        add_cli_tail(state, &mut args);
                    }
                    Ok(LaunchPlan {
                        program: path.display().to_string(),
                        args,
                        envs,
                        dir: path.parent().map(|p| p.to_path_buf()),
                        summary: format!("{exe} natively"),
                    })
                }
                Os::Linux => {
                    let proton = proton_for(state, Some(install)).ok_or("No Proton found. Install GE-Proton or Proton Experimental.")?;
                    if procs::which("umu-run").is_none() {
                        return Err("umu-run is not installed (package: umu-launcher).".into());
                    }
                    envs.push(("GAMEID".into(), "umu-default".into()));
                    envs.push(("PROTONPATH".into(), proton.display().to_string()));
                    // A Windows program reads Wine paths, not Unix ones.
                    for (key, value) in &mut envs {
                        if is_path_var(key) && value.starts_with('/') {
                            *value = platform::to_wine_path(std::path::Path::new(value.as_str()));
                        }
                    }
                    let mut args = vec![path.display().to_string()];
                    if cli {
                        args.push("run".into());
                    }
                    args.push(platform::to_wine_path(std::path::Path::new(&game)));
                    if cli {
                        args.push("--execute".into());
                        add_cli_tail(state, &mut args);
                    }
                    Ok(LaunchPlan {
                        program: "umu-run".into(),
                        args,
                        envs,
                        dir: path.parent().map(|p| p.to_path_buf()),
                        summary: format!("{exe} through Proton"),
                    })
                }
                Os::Other => Err("unsupported platform".into()),
            }
        }
        Layout::Native { file } => {
            let path = dir.join(file);
            if !path.is_file() {
                return Err(format!("program not found: {}", path.display()));
            }
            match state.os {
                Os::Linux => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        if let Ok(meta) = std::fs::metadata(&path) {
                            let mut perm = meta.permissions();
                            perm.set_mode(perm.mode() | 0o755);
                            let _ = std::fs::set_permissions(&path, perm);
                        }
                    }
                    Ok(LaunchPlan {
                        program: path.display().to_string(),
                        args: Vec::new(),
                        envs,
                        dir: path.parent().map(|p| p.to_path_buf()),
                        summary: format!("{file} natively on Linux"),
                    })
                }
                _ => Err(format!("{file} is a Linux-native program; it cannot run on this platform.")),
            }
        }
        Layout::Larp => plan(state, env),
        Layout::Source { build } => Err(format!("{} is source code: build it first ({build}) from the Builds tab.", install.name)),
        Layout::Unknown => Err(format!(
            "{} has no recognised start file. Set a start command for it on the Builds tab.",
            install.name
        )),
    }
}

fn set_default_env(envs: &mut Vec<(String, String)>, key: &str, value: String) {
    if !envs.iter().any(|(k, _)| k == key) {
        envs.push((key.to_string(), value));
    }
}

fn is_path_var(key: &str) -> bool {
    matches!(
        key,
        "LARP_DATA_DIR"
            | "LARP_CACHE_DIR"
            | "LARP_FSR_PATH"
            | "GAME_EXE"
            | "VICTORY_GAME_EXE"
            | "GTA_EXE"
            | "GAME_DIR"
            | "LARP_GAME_DIR"
            | "VICTORY_GAME_DIR"
    ) || key.ends_with("_GAME_EXE")
        || key.ends_with("_GAME_DIR")
}

/// Console, budget and extra arguments chosen in the launcher.
fn run_option_args(state: &State) -> Vec<String> {
    let mut args = Vec::new();
    let console = state.prefs.console.trim();
    if console == "series-s" || console == "series-x" {
        args.push("--console".into());
        args.push(console.to_string());
    }
    if !state.prefs.stream_budget.trim().is_empty() {
        args.push("--stream-budget".into());
        args.push(state.prefs.stream_budget.trim().to_string());
    }
    if !state.prefs.card_budget.trim().is_empty() {
        args.push("--card-budget".into());
        args.push(state.prefs.card_budget.trim().to_string());
    }
    args.extend(state.prefs.extra_args.split_whitespace().map(str::to_string));
    args
}

fn add_cli_tail(state: &State, args: &mut Vec<String>) {
    let console = state.prefs.console.trim();
    if console == "series-s" || console == "series-x" {
        args.push("--console".into());
        args.push(console.to_string());
    }
    if !state.prefs.stream_budget.trim().is_empty() {
        args.push("--stream-budget".into());
        args.push(state.prefs.stream_budget.trim().to_string());
    }
    if !state.prefs.card_budget.trim().is_empty() {
        args.push("--card-budget".into());
        args.push(state.prefs.card_budget.trim().to_string());
    }
    let tail: Vec<String> = state.prefs.extra_args.split_whitespace().map(str::to_string).collect();
    if !tail.is_empty() {
        args.push("--".into());
        args.extend(tail);
    }
}

/// Whether an executable understands the Larp-family `run <game> --execute`
/// command line. The flag is compiled into every such runtime; simple ones and
/// GUI launchers lack it and take the game path directly.
pub fn has_execute_cli(path: &std::path::Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let needle = b"--execute";
    let mut buf = vec![0u8; 512 * 1024];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let Ok(n) = file.read(&mut buf) else { return false };
        if n == 0 {
            return false;
        }
        let mut data = carry.split_off(0);
        data.extend_from_slice(&buf[..n]);
        if data.windows(needle.len()).any(|w| w == needle) {
            return true;
        }
        let keep = (needle.len() - 1).min(data.len());
        carry.extend_from_slice(&data[data.len() - keep..]);
    }
}

/// Minimal shell-like splitting: spaces separate, double or single quotes group.
pub fn shell_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in text.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                any = true;
            }
            None if c.is_whitespace() => {
                if !cur.is_empty() || any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            None => cur.push(c),
        }
    }
    if !cur.is_empty() || any {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn detects_the_larp_family_execute_flag() {
        let dir = std::env::temp_dir().join(format!("llauncher-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cli = dir.join("vodka.exe");
        fs::write(&cli, b"MZ...run\0--execute\0--console\0").unwrap();
        let gui = dir.join("plain.exe");
        fs::write(&gui, b"MZ...just a launcher").unwrap();
        assert!(has_execute_cli(&cli));
        assert!(!has_execute_cli(&gui));
        let _ = fs::remove_dir_all(&dir);
    }
}
