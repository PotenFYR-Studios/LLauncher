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
    let data = state.data_dir();
    let cache = state.cache_dir();
    let mut out: Vec<(String, String)> = Vec::new();

    out.push(("LARP_LINUX_CONFIG".into(), state.linux_env.display().to_string()));
    out.push(("LARP_LINUX_DATA".into(), data.display().to_string()));
    out.push(("LARP_LINUX_CACHE".into(), cache.display().to_string()));
    out.push(("WINEPREFIX".into(), data.join("pfx").display().to_string()));
    if let Some(game) = state.game_exe() {
        out.push(("LARP_GAME_EXE".into(), game.display().to_string()));
    }
    if state.os == Os::Linux
        && !state.prefs.linux_proton.trim().is_empty() {
            out.push(("PROTONPATH".into(), util::expand_path(&state.prefs.linux_proton).display().to_string()));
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
        out.push((key, value));
    }
    // The launcher profile has the last word.
    for (key, value) in &state.prefs.overrides {
        out.retain(|(k, _)| k != key);
        out.push((key.clone(), value.clone()));
    }
    // run.sh sources LARP_LINUX_CONFIG after this environment is set, which
    // would put the file's own values back. Point it at an overlay instead:
    // the user's file followed by the profile. The user's file is not changed.
    if state.os == Os::Linux && !state.prefs.overrides.is_empty() {
        match crate::profile::write_overlay(env, &state.prefs.overrides) {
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
            let proton = state
                .proton_path()
                .ok_or_else(|| "No Proton found. Install GE-Proton or set a Proton path.".to_string())?;
            if procs::which("umu-run").is_none() {
                return Err("umu-run is not installed (package: umu-launcher).".into());
            }
            let mut envs = envs;
            envs.push(("GAMEID".into(), "umu-default".into()));
            envs.push(("PROTONPATH".into(), proton.display().to_string()));
            let mut args = vec![platform::to_wine_path(&larp)];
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
/// Windows executable (through Proton on Linux) or a command the user wrote.
/// The game path is passed as the first argument and in common variables.
pub fn plan_generic(
    state: &State,
    env: &EnvFile,
    install: &crate::library::Install,
) -> Result<LaunchPlan, String> {
    use crate::library::Layout;
    let game = state.game_exe();
    let mut envs = base_env(state, env);
    if let Some(game) = &game {
        for key in ["GAME_EXE", "VICTORY_GAME_EXE", "GTA_EXE"] {
            envs.push((key.into(), game.display().to_string()));
        }
        if let Some(dir) = game.parent() {
            for key in ["GAME_DIR", "LARP_GAME_DIR"] {
                envs.push((key.into(), dir.display().to_string()));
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
            let (program, mut args) = if script.ends_with(".ps1") {
                ("powershell".to_string(), vec!["-NoProfile".into(), "-ExecutionPolicy".into(), "Bypass".into(), "-File".into(), path.display().to_string()])
            } else if script.ends_with(".bat") || script.ends_with(".cmd") {
                ("cmd".to_string(), vec!["/C".into(), path.display().to_string()])
            } else {
                ("bash".to_string(), vec![path.display().to_string()])
            };
            if let Some(g) = &game_arg
                && state.prefs.pass_game_arg {
                    args.push(g.clone());
                }
            let script_dir = path.parent().map(|p| p.to_path_buf()).unwrap_or(dir);
            Ok(LaunchPlan { program, args, envs, dir: Some(script_dir), summary: format!("{script} of {}", install.name) })
        }
        Layout::Exe { exe } => {
            let path = dir.join(exe);
            let game = game_arg.ok_or("No game executable chosen. Set it on the Play tab.")?;
            match state.os {
                Os::Windows => Ok(LaunchPlan {
                    program: path.display().to_string(),
                    args: vec![game],
                    envs,
                    dir: path.parent().map(|p| p.to_path_buf()),
                    summary: format!("{exe} natively"),
                }),
                Os::Linux => {
                    let proton = state.proton_path().ok_or("No Proton found. Install GE-Proton or Proton Experimental.")?;
                    if procs::which("umu-run").is_none() {
                        return Err("umu-run is not installed (package: umu-launcher).".into());
                    }
                    envs.push(("GAMEID".into(), "umu-default".into()));
                    envs.push(("PROTONPATH".into(), proton.display().to_string()));
                    let game_path = std::path::PathBuf::from(&game);
                    Ok(LaunchPlan {
                        program: "umu-run".into(),
                        args: vec![path.display().to_string(), platform::to_wine_path(&game_path)],
                        envs,
                        dir: path.parent().map(|p| p.to_path_buf()),
                        summary: format!("{exe} through Proton"),
                    })
                }
                Os::Other => Err("unsupported platform".into()),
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
