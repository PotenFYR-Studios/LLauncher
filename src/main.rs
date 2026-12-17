#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! LLauncher: a launcher for GTA VI PC builds.
//!
//! `core/` is the logic that knows about builds, settings and the layer,
//! `app/` is the launcher's state and behaviour, and `ui/` is the Slint window
//! (`ui/*.slint` for the look, `src/ui/` to fill it and route its actions).

mod app;
mod core;
mod ui;

pub use crate::core::{
    buildcfg, builds, cleanup, components, desktop, envcfg, hardware, help, icon, launch, library, platform, portwatch, presets,
    procs, profile, saves, settings, smart, state, theme, util,
};

use std::path::PathBuf;

use crate::envcfg::EnvFile;
use crate::state::State;

pub fn default_icon_path(st: &State) -> PathBuf {
    let candidates = st.game_exe().and_then(|g| g.parent().map(|d| d.join("xbs_logo_480.png")));
    if let Some(path) = candidates
        && path.exists() {
            return path;
        }
    st.root.join("bin").join("xbs_logo_480.png")
}

/// The launcher's doodle logo (assets/logo.svg, rendered by assets/logo-gen.py).
pub const LOGO_256: &[u8] = include_bytes!("../assets/logo-256.png");

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let autostart = args.iter().any(|a| a == "--play");
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("llauncher {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--install-shortcut") {
        let st = state::State::load();
        let icon = if st.prefs.icon_png.trim().is_empty() {
            default_icon_path(&st)
        } else {
            std::path::PathBuf::from(&st.prefs.icon_png)
        };
        let targets = desktop::DesktopTargets {
            desktop: true,
            menu: true,
            name: st.prefs.desktop_name.clone(),
            comment: st.prefs.desktop_comment.clone(),
            icon: Some(icon),
        };
        match desktop::create(&st, &targets) {
            Ok(created) => {
                for path in created.paths {
                    println!("{}", path.display());
                }
                for message in created.messages {
                    eprintln!("{message}");
                }
            }
            Err(err) => {
                eprintln!("could not create the shortcut: {err}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--print-hardware") {
        let hw = hardware::Hardware::probe();
        println!("CPU: {} ({} threads)", hw.cpu, hw.threads);
        println!("RAM: {:.1} GB", hw.ram_gb);
        for gpu in &hw.gpus {
            println!(
                "GPU: {} | vendor={} | {:.0} MB | {} | driver={}",
                gpu.name,
                gpu.vendor,
                gpu.vram_mb,
                if gpu.is_discrete { "discrete" } else { "integrated" },
                gpu.driver
            );
        }
        if let Some(primary) = hw.primary_gpu() {
            println!("Primary: {} (tier {})", primary.name, hardware::gpu_tier(primary));
        }
        for display in &hw.displays {
            println!(
                "Display: {} {}x{} {:.0} Hz{}",
                display.name,
                display.width,
                display.height,
                display.refresh_hz,
                if display.primary { " (primary)" } else { "" }
            );
        }
        return;
    }
    if args.iter().any(|a| a == "--print-portwatch") {
        match portwatch::fetch() {
            Ok(feed) => {
                let mut st = State::load();
                portwatch::save_cache(&st.config_dir, &feed);
                st.prefs.portwatch_last = feed.fetched_at;
                st.save_prefs();
                println!(
                    "{} · updated {} · {} projects ({} available, {} playable or beyond) · Lab {} builds",
                    feed.site,
                    feed.updated,
                    feed.entries.len(),
                    feed.available_count(),
                    feed.playable_count(),
                    feed.lab.builds.len()
                );
                for entry in feed.entries.iter().take(20) {
                    println!(
                        "{:>2}. {:<32} {:<12} {:>5.1}%  {:>6}  {:<42} {}",
                        entry.rank,
                        entry.effort.name,
                        entry.stage,
                        entry.score,
                        entry.effort.gta.as_ref().map(|g| format!("{:.0}fps", g.fps)).unwrap_or_default(),
                        entry.effort.repo.clone().unwrap_or_default(),
                        if entry.available { "" } else { &entry.reason }
                    );
                }
            }
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(2);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--print-saves") {
        let st = State::load();
        let info = saves::info(&st);
        println!("vault: {}", saves::vault_dir(&st).display());
        println!(
            "shared: {} · {} save files · {} backups",
            if info.locations.iter().any(|l| l.linked) { "yes" } else { "no" },
            info.save_files,
            info.backups.len()
        );
        for loc in &info.locations {
            let state = if loc.linked {
                "shared".to_string()
            } else if let Some(target) = &loc.foreign_link {
                format!("linked to {}", target.display())
            } else if loc.exists {
                "separate".to_string()
            } else {
                "missing".to_string()
            };
            println!("- {:<44} {:<10} {}", loc.label, state, loc.saves.display());
        }
        return;
    }
    if args.iter().any(|a| a == "--print-plan") {
        let st = State::load();
        let env = EnvFile::load(&st.linux_env);
        let generic = st.library.active_install().filter(|i| i.layout != library::Layout::Larp || !i.command.trim().is_empty()).cloned();
        let wrapper = st.library.active_install().map(|i| i.wrapper.clone()).unwrap_or_default();
        let planned = match &generic {
            Some(install) => launch::plan_generic(&st, &env, install),
            None => launch::plan(&st, &env),
        }
        .map(|p| launch::apply_wrapper(p, &wrapper));
        match planned {
            Ok(plan) => {
                println!("{}", plan.command_preview());
                println!("cwd: {}", plan.dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default());
                for (key, value) in &plan.envs {
                    println!("{key}={value}");
                }
            }
            Err(err) => {
                eprintln!("cannot plan a launch: {err}");
                std::process::exit(2);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--list-releases") {
        match builds::fetch_releases() {
            Ok(releases) => {
                let os = platform::Os::detect();
                let hw = hardware::Hardware::probe();
                let vendor = hw.vendor().to_string();
                for release in releases {
                    println!(
                        "{}  {}  {}",
                        release.tag_name,
                        release.date(),
                        if release.prerelease { "test  " } else { "stable" }
                    );
                    for asset in &release.assets {
                        if asset.is_package() {
                            println!(
                                "    {:<58} {:>9}  {} / {} / {}",
                                asset.name,
                                asset.human_size(),
                                builds::describe_os(asset.os()),
                                asset.flavor_label(),
                                format!("{:?}", asset.kind()).to_uppercase()
                            );
                        }
                    }
                }
                let _ = (os, vendor);
            }
            Err(err) => {
                eprintln!("could not read releases: {err}");
                std::process::exit(2);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "llauncher {}\n\n\
             Usage: llauncher [--play]\n\n\
             --play     open and start the game with the saved profile\n\
             --list-releases  print the published builds and exit\n\
             --print-hardware print the detected GPUs, CPU and displays\n\
             --print-plan     print the launch command and environment\n\
             --print-portwatch fetch and print the PortWatch tracker\n\
             --print-saves   print the save folders and vault state\n\
             --install-shortcut  create the desktop and menu shortcut\n\
             --version  print the launcher version\n\
             --help     this text\n",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }

    // One window per user. The lock is released by the OS on exit, so a crash
    // does not leave a stale "already running" state.
    let _instance = match crate::core::instance::acquire() {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            crate::core::instance::show_already_running();
            return;
        }
        Err(err) => {
            eprintln!("single-instance check failed: {err}");
            None
        }
    };

    // The interface scale is read once, at start (Slint's own scale factor).
    if std::env::var_os("SLINT_SCALE_FACTOR").is_none() {
        let scale = State::load().prefs.ui_scale;
        if scale > 0.0 && (scale - 1.0).abs() > 0.01 {
            // SAFETY: still single-threaded here; nothing else reads the environment yet.
            unsafe { std::env::set_var("SLINT_SCALE_FACTOR", format!("{scale:.2}")) };
        }
    }
    let snapshot = std::env::var_os("LLAUNCHER_SNAPSHOT").map(PathBuf::from);
    if let Err(err) = ui::run(autostart, snapshot) {
        eprintln!("llauncher: {err}");
        std::process::exit(1);
    }
}
