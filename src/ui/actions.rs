//! Every button and field in the UI ends up here.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use slint::ComponentHandle;

use super::{view, Bridge, MainWindow, Ui};
use crate::app::{ops::open_url, App, ConfirmAction, Pick};
use crate::core::{builds, cleanup, components, desktop, presets, saves, smart, state, util};

pub fn connect(window: &MainWindow, bridge: &Rc<RefCell<Bridge>>) {
    let ui = window.global::<Ui>();

    {
        let bridge = bridge.clone();
        let weak = window.as_weak();
        ui.on_act(move |action, arg| {
            let Some(window) = weak.upgrade() else { return };
            let Ok(mut b) = bridge.try_borrow_mut() else { return };
            act(&mut b.app, &window, action.as_str(), arg.as_str());
            b.dirty = true;
            view::sync(&window, &mut b);
        });
    }
    {
        let bridge = bridge.clone();
        let weak = window.as_weak();
        ui.on_act2(move |action, a, c| {
            let Some(window) = weak.upgrade() else { return };
            let Ok(mut b) = bridge.try_borrow_mut() else { return };
            act2(&mut b.app, action.as_str(), a.as_str(), c.as_str());
            b.dirty = true;
            view::sync(&window, &mut b);
        });
    }
    {
        let bridge = bridge.clone();
        let weak = window.as_weak();
        ui.on_navigate(move |page, sub| {
            let Some(window) = weak.upgrade() else { return };
            let Ok(mut b) = bridge.try_borrow_mut() else { return };
            b.app.navigate(page.as_str(), sub.as_str());
            b.dirty = true;
            view::sync(&window, &mut b);
        });
    }
    {
        let bridge = bridge.clone();
        let weak = window.as_weak();
        ui.on_set_opt(move |key, value| {
            let Some(window) = weak.upgrade() else { return };
            let Ok(mut b) = bridge.try_borrow_mut() else { return };
            b.app.set_option(key.as_str(), value.as_str());
            b.dirty = true;
            view::sync(&window, &mut b);
        });
    }
    {
        let bridge = bridge.clone();
        let weak = window.as_weak();
        ui.on_reset_opt(move |key| {
            let Some(window) = weak.upgrade() else { return };
            let Ok(mut b) = bridge.try_borrow_mut() else { return };
            b.app.reset_option(key.as_str());
            b.dirty = true;
            view::sync(&window, &mut b);
        });
    }
    {
        let bridge = bridge.clone();
        let weak = window.as_weak();
        ui.on_text_changed(move |field, value| {
            let Some(window) = weak.upgrade() else { return };
            let Ok(mut b) = bridge.try_borrow_mut() else { return };
            text_changed(&mut b.app, field.as_str(), value.as_str());
            b.dirty = true;
            view::sync(&window, &mut b);
        });
    }
    {
        let bridge = bridge.clone();
        ui.on_copy(move |text| {
            let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())).is_ok();
            if let Ok(mut b) = bridge.try_borrow_mut() {
                if ok {
                    b.app.toast_tone("Copied.", 1);
                } else {
                    b.app.toast_tone("Could not reach the clipboard.", 3);
                }
            }
        });
    }
    ui.on_open_url(|url| open_url(url.as_str()));
}

fn flag(arg: &str) -> Option<(&str, bool)> {
    let (k, v) = arg.split_once('=')?;
    Some((k, v == "1" || v == "true" || v == "on"))
}

fn split2(arg: &str) -> (String, String) {
    match arg.split_once('|') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (arg.to_string(), String::new()),
    }
}

pub fn act(app: &mut App, window: &MainWindow, action: &str, arg: &str) {
    match action {
        // ---- chrome
        "play" => app.start_game(),
        "stop-game" => app.ask("Stop the game", "Stop the running game? Unsaved progress is lost.", "Stop", ConfirmAction::StopGame),
        "confirm-yes" => {
            if let Some(confirm) = app.confirm.take() {
                app.execute_confirm(confirm.action);
            }
        }
        "confirm-no" => app.confirm = None,
        "error-close" => app.error = None,
        "task-cancel" => {
            if let Some(task) = &app.task {
                task.request_cancel();
            }
        }
        "task-dismiss" => {
            if app.task.as_ref().map(|t| t.done).unwrap_or(false) {
                app.task = None;
            }
        }
        "log-show" => {
            app.st.prefs.show_log = !app.st.prefs.show_log;
            app.st.save_prefs();
            if app.st.prefs.show_log {
                window.invoke_log_to_end();
            }
        }
        "log-hide" => {
            app.st.prefs.show_log = false;
            app.st.save_prefs();
        }
        "log-clear" => {
            if app.task.as_ref().map(|t| t.done).unwrap_or(false) {
                app.task = None;
            }
            app.game_log.clear();
        }
        "log-copy" => {
            let text = app.current_log().join("\n");
            let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).is_ok();
            app.toast_tone(if ok { "Log copied." } else { "Could not reach the clipboard." }, if ok { 1 } else { 3 });
        }
        "pref" => {
            if let Some((key, on)) = flag(arg) {
                set_pref(app, key, on);
            }
        }
        "install-setting" => {
            let mut parts = arg.splitn(3, '|');
            if let (Some(id), Some(field), Some(value)) = (parts.next(), parts.next(), parts.next()) {
                let saved = app.st.library.installs.iter_mut().find(|i| i.id == id).map(|i| {
                    match field {
                        "proton" => i.proton = value.to_string(),
                        "wrapper" => i.wrapper = value.to_string(),
                        "pre" => i.pre_launch = value.to_string(),
                        "post" => i.post_launch = value.to_string(),
                        "command" => i.command = value.to_string(),
                        _ => {}
                    }
                    i.name.clone()
                });
                if let Some(name) = saved {
                    app.st.save_library();
                    app.toast(format!("Saved {} for {}.", field, name));
                }
            }
        }
        "source-channel" => {
            let msg = app.st.library.sources.iter_mut().find(|s| s.id == arg).map(|s| {
                s.channel = match s.channel_or_all() {
                    "stable" => "test".into(),
                    "test" => "all".into(),
                    _ => "stable".into(),
                };
                format!("{} channel: {}.", s.name, s.channel)
            });
            if let Some(msg) = msg {
                app.st.save_library();
                app.toast(msg);
            }
        }
        "source-auto" => {
            let msg = app.st.library.sources.iter_mut().find(|s| s.id == arg).map(|s| {
                s.auto_download = !s.auto_download;
                format!("{} automatic downloads {}.", s.name, if s.auto_download { "on" } else { "off" })
            });
            if let Some(msg) = msg {
                app.st.save_library();
                app.toast(msg);
            }
        }
        "preview-plan" => {
            let generic = app.st.library.active_install().filter(|i| i.layout != crate::core::library::Layout::Larp || !i.command.trim().is_empty()).cloned();
            let planned = match &generic {
                Some(install) => crate::core::launch::plan_generic(&app.st, &app.env, install),
                None => crate::core::launch::plan(&app.st, &app.env),
            };
            let wrapper = app.st.library.active_install().map(|i| i.wrapper.clone()).unwrap_or_default();
            match planned.map(|p| crate::core::launch::apply_wrapper(p, &wrapper)) {
                Ok(plan) => {
                    let mut text = plan.command_preview();
                    text.push_str("\ncwd: ");
                    text.push_str(&plan.dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default());
                    for (k, v) in &plan.envs {
                        text.push_str(&format!("\n{k}={v}"));
                    }
                    app.last_launch = Some(text);
                    app.toast_tone("Launch plan previewed on the Play page.", 5);
                }
                Err(err) => app.report_error("Could not plan the launch", err),
            }
        }
        "compat-fallback-proton" => {
            let Some(install) = app.st.library.active_install().cloned() else {
                app.toast_tone("Choose an active build first.", 2);
                return;
            };
            let current = crate::core::launch::proton_for(&app.st, Some(&install));
            let next = current.as_deref().and_then(crate::core::toolkit::next_proton).or_else(|| crate::core::toolkit::proton_builds().into_iter().next());
            match next {
                Some(p) => {
                    if let Some(i) = app.st.library.installs.iter_mut().find(|i| i.id == install.id) {
                        i.proton = p.display().to_string();
                    }
                    app.st.save_library();
                    app.toast(format!("{} will use {}.", install.name, p.display()));
                }
                None => app.toast_tone("No other Proton build is installed.", 2),
            }
        }
        "health-fix" => {
            let msg = app.st.library.installs.iter_mut().find(|i| i.id == arg).map(|i| {
                i.layout = crate::core::library::detect_layout(&i.path);
                format!("{} detected as {}.", i.name, i.layout.label())
            });
            if let Some(msg) = msg {
                app.st.save_library();
                app.facts.at = None;
                app.toast(msg);
            }
        }
        "space-dedupe" => match crate::core::toolkit::dedupe(&app.st) {
            Ok((files, saved)) => {
                app.sizes.invalidate();
                app.toast(format!("Hard-linked {files} duplicate file(s), saving {}.", util::human_bytes(saved)));
            }
            Err(err) => app.report_error("Could not deduplicate", err),
        },
        "log-bundle" => {
            let log = app.current_log().join("\n");
            let diag = {
                let mut t = format!("LLauncher v{}\n", env!("CARGO_PKG_VERSION"));
                if let Some(i) = app.st.library.active_install() {
                    t.push_str(&format!("Build: {} {}\nLayout: {}\nPath: {}\n", i.name, i.version, i.layout.label(), i.path.display()));
                }
                if let Some(p) = app.st.proton_path() {
                    t.push_str(&format!("Proton: {}\n", p.display()));
                }
                t
            };
            let report = format!("{diag}\n## Log\n```\n{log}\n```\n");
            match crate::core::toolkit::save_report(&app.st, &report) {
                Ok(path) => {
                    let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(report)).is_ok();
                    app.toast(format!("Diagnostic bundle saved to {} ({}).", path.display(), if ok { "copied" } else { "clipboard unavailable" }));
                }
                Err(err) => app.report_error("Could not save the diagnostic bundle", err),
            }
        }
        "tk-report" => {
            let report = crate::core::toolkit::report_markdown(&app.st, &app.hw, app.last_failure.as_deref(), &app.last_tail);
            match crate::core::toolkit::save_report(&app.st, &report) {
                Ok(path) => {
                    let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(report)).is_ok();
                    app.toast(format!("Compatibility report saved to {} ({}).", path.display(), if ok { "copied" } else { "clipboard unavailable" }));
                }
                Err(err) => app.report_error("Could not save the report", err),
            }
        }
        "copy-text" => {
            let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(arg.to_string())).is_ok();
            app.toast_tone(if ok { "Copied." } else { "Could not reach the clipboard." }, if ok { 1 } else { 3 });
        }
        "bundle-export" => app.pick(Pick::BundleExport),
        "bundle-import" => app.pick(Pick::BundleImport),
        "save-sync-pick" => app.pick(Pick::SaveSyncDir),
        "save-sync-now" => match crate::core::toolkit::sync_saves(&app.st) {
            Ok(msg) => app.toast(msg),
            Err(err) => app.report_error("Could not sync saves", err),
        },
        "save-snapshot" => match crate::core::saves::backup(&app.st, "snapshot") {
            Ok((path, bytes)) => app.toast(format!("Save snapshot {} ({}).", path.display(), util::human_bytes(bytes))),
            Err(err) => app.report_error("Could not make a save snapshot", err),
        },
        "mod-add" => app.pick(Pick::ModPath(arg.to_string())),
        "mod-toggle" => {
            let mut parts = arg.splitn(3, '|');
            if let (Some(iid), Some(mid), Some(on)) = (parts.next(), parts.next(), parts.next())
                && let Some(install) = app.install_by_id(iid)
            {
                match crate::core::toolkit::set_mod_enabled(&app.st, &install.id, mid, on == "1") {
                    Ok(msg) => app.toast(msg),
                    Err(err) => app.report_error("Could not change the mod", err),
                }
            }
        }
        "mod-remove" => {
            if let Some((iid, mid)) = arg.split_once('|') {
                match crate::core::toolkit::remove_mod(&app.st, iid, mid) {
                    Ok(msg) => app.toast(msg),
                    Err(err) => app.report_error("Could not remove the mod", err),
                }
            }
        }
        "migrate-settings" => match crate::core::toolkit::migrate_settings(&mut app.st, arg) {
            Ok(msg) => {
                app.st.save_library();
                app.refresh_catalog();
                app.reload_env();
                app.toast(msg);
            }
            Err(err) => app.report_error("Could not migrate settings", err),
        },
        "theme" => {
            app.st.prefs.theme = arg.to_string();
            app.st.save_prefs();
        }
        "quit" => app.quit(),

        // ---- play
        "preset" => {
            let Some(p) = presets::find(arg) else { return };
            let files = app.preset_file_keys(arg);
            let mut message = format!("{}\n\n{}\n\nLaunch values go into the launcher profile; your files keep their own values.", p.name, p.tagline);
            if !files.is_empty() {
                message.push_str(&format!(
                    "\n\nThis preset also modifies settings.ini for: {}. These cannot be passed at launch.",
                    files.join(", ")
                ));
            }
            app.ask(format!("Apply “{}”", p.name), message, "Apply", ConfirmAction::ApplyPreset(arg.to_string()));
        }
        "pick-game" => app.pick(Pick::GameExe),
        "autodetect-game" => match app.st.autodetect_game() {
            Some(found) => {
                app.st.prefs.game_exe = found.display().to_string();
                app.st.save_prefs();
                app.facts.at = None;
                app.toast(format!("Found the game: {}", found.display()));
            }
            None => app.toast_tone("No game executable found in the usual places. Use Browse.", 2),
        },
        "recheck" => {
            app.refresh_facts(true);
            app.verify_exe();
            app.toast_tone("Checked again.", 5);
        }
        "resolve-env" => app.resolve_environment(),
        "run-setup" => app.ask(
            "Run setup",
            "Prepare the Proton prefix, the native d3dcompiler_47 and the FidelityFX DLLs. It may download packages.",
            "Run",
            ConfirmAction::RunSetup,
        ),

        // ---- smart
        "goal" => {
            app.smart_goal = smart::Goal::from_id(arg);
            app.st.prefs.smart_goal = arg.to_string();
            app.st.save_prefs();
        }
        "pin-gpu" => {
            app.st.prefs.render_gpu = arg.to_string();
            app.st.save_prefs();
            app.toast(format!("Smart Tune plans for {arg}."));
        }
        "unpin-gpu" => {
            app.st.prefs.render_gpu.clear();
            app.st.save_prefs();
        }
        "redetect-hw" => {
            app.hw = crate::core::hardware::Hardware::probe();
            app.toast_tone("Hardware detected again.", 5);
        }
        "smart-apply" => {
            let plan = app.smart_plan();
            let files: Vec<String> = plan
                .recs
                .iter()
                .filter(|r| app.rec_current(r) != r.value && app.rec_writes_file(r))
                .map(|r| r.key.clone())
                .collect();
            let mut message = "Apply every recommendation? Launch values go into the launcher profile; your files keep their own values.".to_string();
            if !files.is_empty() {
                message.push_str(&format!("\n\nThis also modifies settings.ini for: {}. These cannot be passed at launch.", files.join(", ")));
            }
            app.ask("Apply Smart Tune", message, "Apply", ConfirmAction::ApplySmart);
        }
        "smart-apply-one" => {
            let plan = app.smart_plan();
            if let Some(rec) = plan.recs.iter().find(|r| r.key == arg) {
                let label = rec.label.clone();
                app.apply_recs(std::slice::from_ref(rec), &label);
            }
        }

        // ---- video
        "use-ini" => {
            let n = app.use_ini_values();
            if n > 0 {
                app.toast_tone(format!("{n} settings.ini value(s) now win at launch. linux.env was not changed."), 1);
            }
        }
        "add-custom-env" => {
            let key = app.custom_var.trim().to_string();
            let value = app.custom_value.trim().to_string();
            let valid = !key.is_empty()
                && key.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                app.toast_tone("Use an environment variable name such as LARP_FOO (letters, digits, underscore).", 3);
            } else if value.is_empty() {
                app.toast_tone("Enter a value for the variable.", 3);
            } else {
                app.set_profile(&key, &value, None);
                app.custom_var.clear();
                app.custom_value.clear();
                app.toast_tone(format!("{key} = {value} (custom launch variable)."), 1);
            }
        }
        "fix-gamepads" => app.install_gamepad_rules(),
        "profile-clear" => {
            if !app.st.prefs.overrides.is_empty() {
                app.ask(
                    "Clear the launcher profile",
                    format!(
                        "Forget the {} value(s) set in LLauncher? Launches then use your linux.env and settings.ini as they are.",
                        app.st.prefs.overrides.len()
                    ),
                    "Clear",
                    ConfirmAction::ClearProfile,
                );
            }
        }
        "profile-export" => app.ask(
            "Save the profile into your files",
            "Write every launcher value into settings.ini (or, for launcher-only values, a marked block in linux.env)? This modifies your configuration files.",
            "Write files",
            ConfirmAction::ExportProfile,
        ),
        "section" => {
            app.options_section = arg.to_string();
            app.st.prefs.options_section = arg.to_string();
            app.st.save_prefs();
        }
        "reload-settings" => {
            app.refresh_catalog();
            app.reload_env();
            app.toast_tone("settings.ini reloaded.", 5);
        }
        "open-settings-folder" => {
            if let Some(dir) = app.st.settings_ini().and_then(|p| p.parent().map(|p| p.to_path_buf())) {
                app.open_path(&dir);
            }
        }
        "edit-settings" => {
            if let Some(path) = app.st.settings_ini() {
                app.edit_file(&path);
            }
        }
        "reset-settings" => app.ask(
            "Reset settings.ini",
            "Set every option in settings.ini back to default? This modifies settings.ini; the launcher profile is kept.",
            "Reset",
            ConfirmAction::ResetSettings,
        ),
        "restore-settings" => app.restore_settings_backup(),

        // ---- library
        "add-source" => {
            let repo = app.new_source.trim().to_string();
            let Some(repo) = crate::core::library::parse_repo(&repo) else {
                app.toast_tone("Enter a GitHub repository as owner/name or its URL.", 2);
                return;
            };
            let name = if app.new_source_name.trim().is_empty() {
                repo.split('/').next_back().unwrap_or(&repo).to_string()
            } else {
                app.new_source_name.trim().to_string()
            };
            app.add_repo_source(&repo, &name, "", None, false);
            app.new_source.clear();
            app.new_source_name.clear();
        }
        "toggle-source" => {
            if app.selected_source.as_deref() == Some(arg) {
                app.selected_source = None;
            } else {
                app.selected_source = Some(arg.to_string());
                if !app.source_releases.contains_key(arg) {
                    app.fetch_source(arg);
                }
            }
        }
        "fetch-source" => {
            app.source_releases.remove(arg);
            app.selected_source = Some(arg.to_string());
            app.fetch_source(arg);
        }
        "clone-source" => app.clone_source(arg),
        "remove-source" => {
            let name = app.st.library.source(arg).map(|s| s.name.clone()).unwrap_or_default();
            app.ask(
                "Remove source",
                format!("Remove {name} from your sources? Builds installed from it stay until you delete them."),
                "Remove",
                ConfirmAction::RemoveSource(arg.to_string()),
            );
        }
        "toggle-release" => {
            if !app.open_releases.remove(arg) {
                app.open_releases.insert(arg.to_string());
            }
        }
        "lib-install" => {
            let mut parts = arg.splitn(3, '|');
            let (Some(src), Some(tag), Some(asset)) = (parts.next(), parts.next(), parts.next()) else { return };
            app.install_release_to_library(src, tag, asset);
        }
        "activate-install" => app.activate_install(arg),
        "expand-install" => {
            app.expanded_install = if app.expanded_install.as_deref() == Some(arg) { None } else { Some(arg.to_string()) };
        }
        "pull-clone" => app.pull_clone(arg),
        "build-install" => {
            let name = app.install_by_id(arg).map(|i| i.name).unwrap_or_default();
            let how = app.install_by_id(arg).and_then(|i| crate::app::ops::build_method(&i)).unwrap_or_default();
            app.ask(
                format!("Build {name}"),
                format!("Run “{how}” in its folder? Building runs code from that repository on this PC."),
                "Build",
                ConfirmAction::BuildInstall(arg.to_string()),
            );
        }
        "clean-clone" => app.ask(
            "Clean build files",
            "Delete files git ignores (build output, caches) in this clone?",
            "Clean",
            ConfirmAction::CleanClone(arg.to_string()),
        ),
        "start-side" => app.start_side(arg),
        "stop-external" => app.stop_external(arg),
        "perf-export" => app.pick(Pick::PerfExport),
        "benchmark" => app.start_benchmark(),
        "profile-share" => app.pick(Pick::ProfileExport),
        "profile-import" => app.pick(Pick::ProfileImport),
        "backup-copy-pick" => app.pick(Pick::BackupCopyDir),
        "backup-copy-clear" => {
            app.st.prefs.backup_copy_dir.clear();
            app.st.save_prefs();
        }
        "backup-every" => {
            app.st.prefs.backup_every_hours = match arg {
                "Every 6 hours" => 6,
                "Every day" => 24,
                "Every week" => 168,
                _ => 0,
            };
            app.st.save_prefs();
        }
        "delete-install-data" => {
            let Some(install) = app.install_by_id(arg) else { return };
            let data = app.st.build_data_dir(&install);
            app.ask(
                format!("Delete {} and its data", install.name),
                format!(
                    "Delete the build folder {} and its extra data {} (settings, prefix copies and caches)?\n\nSaves and storage are backed up and kept; the build folder itself is removed. The common folders and other builds are not touched.",
                    install.path.display(),
                    data.display()
                ),
                "Delete both",
                ConfirmAction::RemoveInstallWithData(arg.to_string()),
            );
        }
        "update-install" => app.update_install(arg),
        "copy-saves-into" => app.ask_copy_saves(arg),
        "perf-clear" => {
            app.st.prefs.sessions.clear();
            app.st.save_prefs();
            app.toast_tone("Performance history cleared.", 5);
        }
        "auto-clean" => {
            let days = match arg {
                "After 14 days" => 14,
                "After 30 days" => 30,
                "After 60 days" => 60,
                "After 90 days" => 90,
                _ => 0,
            };
            app.st.prefs.auto_clean_days = days;
            // Builds played before history was kept count as played today, so
            // turning this on never clears the caches of a build in regular use.
            let now = util::now_secs();
            for i in app.st.library.installs.clone() {
                app.st.prefs.last_played.entry(i.id).or_insert(now);
            }
            app.st.prefs.last_auto_clean = now;
            app.st.save_prefs();
            if days > 0 {
                app.toast_tone(format!("Shader caches of builds unplayed for {days} days are cleared automatically."), 5);
            }
        }
        "auto-clean-now" => app.auto_clean(true),
        "min-free" => {
            let gb = arg.trim_end_matches(" GB").parse::<u32>().unwrap_or(0);
            app.st.prefs.min_free_gb = gb;
            app.st.save_prefs();
            app.smart_clean_at = None; // check now
            if gb > 0 {
                app.toast_tone(format!("Smart cleanup keeps at least {gb} GB free on the cache drive."), 5);
            }
        }
        "smart-clean-now" => {
            if app.gaming() {
                app.toast_tone("Cleanup waits until the game is closed.", 2);
            } else {
                app.smart_clean(true);
            }
        }
        "stop-side" => app.stop_side(arg),
        "clear-build-shaders" => app.ask_clear_build_caches(arg, true),
        "clear-build-caches" => app.ask_clear_build_caches(arg, false),
        "delete-build-leftover" => app.ask(
            "Delete leftover build data",
            format!("Delete {arg}?\n\nIt belonged to a build that is no longer in the library. Saves and storage inside are backed up and kept; other data is removed."),
            "Delete",
            ConfirmAction::DeleteBuildLeftover(PathBuf::from(arg)),
        ),
        "forget-install" => app.execute_confirm(ConfirmAction::RemoveInstall { id: arg.to_string(), delete_files: false }),
        "delete-install" => {
            let Some(install) = app.install_by_id(arg) else { return };
            app.ask(
                format!("Delete {}", install.name),
                format!(
                    "Delete the build folder {}?\n\n{}\n\nThis cannot be undone.",
                    install.path.display(),
                    app.delete_keeps()
                ),
                "Delete",
                ConfirmAction::RemoveInstall { id: arg.to_string(), delete_files: true },
            );
        }
        "add-folder" => app.pick(Pick::LibraryFolder),
        "discover-local" => {
            let found = crate::core::library::discover_local(std::slice::from_ref(&app.st.root));
            let mut added = 0;
            for path in found {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if app.st.library.register_local(&path, &name).is_some() {
                    added += 1;
                }
            }
            app.st.save_library();
            app.toast(format!("Found {added} new build folder(s)."));
        }
        "open-library" => {
            let dir = app.st.library_dir();
            let _ = std::fs::create_dir_all(&dir);
            app.open_path(&dir);
        }
        "pick-library-dir" => app.pick(Pick::LibraryDir),
        "open-path" => app.open_path(&PathBuf::from(arg)),

        // ---- updates
        "check-updates" => app.check_updates(),
        "update-now" => {
            if let Some((tag, asset, url, size)) = app.update_offer() {
                app.offer_install(tag, asset, url, size);
            }
        }
        "repair" => {
            if let Some((tag, asset, url, size)) = app.repair_offer() {
                app.offer_install(tag, asset, url, size);
            }
        }
        "upd-install" => {
            let (tag, asset) = split2(arg);
            let found = app
                .releases
                .iter()
                .find(|r| r.tag_name == tag)
                .and_then(|r| r.assets.iter().find(|a| a.name == asset))
                .map(|a| (a.browser_download_url.clone(), a.size));
            if let Some((url, size)) = found {
                app.offer_install(tag, asset, url, size);
            }
        }
        "verify-exe" => {
            app.verify_exe();
            app.toast_tone("Checking larp.exe against BUILD.txt…", 5);
        }
        "open-root" => {
            let root = app.st.root.clone();
            app.open_path(&root);
        }
        "restore-rollback" => {
            let path = PathBuf::from(arg);
            let label = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            app.ask(
                "Roll back",
                format!("Put back the files saved in {label}? The current files of the build are replaced."),
                "Roll back",
                ConfirmAction::RestoreBackup(path, label),
            );
        }
        "delete-rollback" => app.ask("Delete rollback archive", arg.to_string(), "Delete", ConfirmAction::DeleteBackup(PathBuf::from(arg))),
        "delete-download" => {
            app.execute_confirm(ConfirmAction::DeletePaths(vec![PathBuf::from(arg)], "the download".into()));
        }
        "delete-downloads" => {
            let paths: Vec<PathBuf> = app.facts.downloads.iter().map(|(_, p, _)| p.clone()).collect();
            if !paths.is_empty() {
                let total: u64 = app.facts.downloads.iter().map(|(_, _, b)| *b).sum();
                app.ask(
                    "Delete downloads",
                    format!("Delete {} downloaded package(s), {}?", paths.len(), util::human_bytes(total)),
                    "Delete",
                    ConfirmAction::DeletePaths(paths, "downloaded packages".into()),
                );
            }
        }

        // ---- portwatch
        "pw-refresh" => app.refresh_portwatch(),
        "pw-site" => {
            let site = if app.portwatch.site.is_empty() { crate::core::portwatch::PORTWATCH_SITE.to_string() } else { app.portwatch.site.clone() };
            open_url(&site);
        }
        "pw-view" => app.portwatch_view = arg.to_string(),
        "pw-unavailable" => {
            app.show_unavailable = arg == "1";
            app.st.prefs.pw_unavailable = app.show_unavailable;
            app.st.save_prefs();
        }
        "pw-reset" => {
            app.portwatch_query.clear();
            app.portwatch_gpu = "all".into();
            app.portwatch_tier = "all".into();
            app.portwatch_sort = "rank".into();
            app.show_unavailable = true;
            app.st.prefs.pw_query.clear();
            app.st.prefs.pw_gpu = "all".into();
            app.st.prefs.pw_tier = "all".into();
            app.st.prefs.pw_sort = "rank".into();
            app.st.prefs.pw_unavailable = true;
            app.st.save_prefs();
        }
        "pw-expand" => {
            app.portwatch_expanded = if app.portwatch_expanded.as_deref() == Some(arg) { None } else { Some(arg.to_string()) };
        }
        "pw-install" => app.install_portwatch_project(arg),
        "pw-add" => app.add_portwatch_project(arg, false),
        "pw-clone" => app.add_portwatch_project(arg, true),
        "pw-add-repo" => {
            let (repo, name) = split2(arg);
            app.add_repo_source(&repo, &name, "", None, false);
        }
        "pw-repo-install" => app.install_portwatch_repo(arg),
        "pw-repo-source" => app.source_portwatch_repo(arg, true),

        // ---- components
        "comp-auto" => {
            let ids = app.missing_recommended();
            app.auto_install(ids);
        }
        "comp-all" => {
            let ids = app.missing_all();
            if ids.is_empty() {
                app.toast("Every component that can be installed automatically is already installed.");
            } else {
                let names: Vec<&str> = ids.iter().filter_map(|id| components::def(id)).map(|d| d.name).collect();
                let nvidia_only = app.hw.vendor() != "nvidia"
                    && ids.iter().filter_map(|id| components::def(id)).any(|d| matches!(d.need, components::Need::Nvidia));
                app.ask(
                    "Install every component",
                    format!(
                        "Install {}?\n\nEach comes from the best copy on this PC or its official download, into this build's bin folder.{}",
                        names.join(", "),
                        if nvidia_only { "\n\nNVIDIA-only parts (DLSS, Streamline) are installed too but only used on an NVIDIA card." } else { "" }
                    ),
                    "Install",
                    ConfirmAction::InstallAllComponents,
                );
            }
        }
        "comp-scan" => app.scan_components(),
        "comp-use-fg" => {
            // MVFG needs generation on: keep the user's multiplier, or start at 2x.
            let generation = app.effective("LARP_FRAME_GENERATION").unwrap_or_default();
            if matches!(generation.as_str(), "" | "off" | "default") {
                app.set_option("env:LARP_FRAME_GENERATION", "2x");
            }
            app.set_option("env:LARP_FRAME_GENERATOR", "mvfg");
        }
        "go" => {
            let (page, sub) = arg.split_once('|').unwrap_or((arg, ""));
            app.navigate(page, sub);
        }
        "comp-redetect" => {
            app.refresh_components();
            app.toast_tone("Checking the build folder again.", 5);
        }
        "comp-install" => {
            if let Some(def) = components::def(arg) {
                app.auto_install(vec![def.id]);
            }
        }
        "comp-import" => app.pick(Pick::ComponentFile(arg.to_string())),
        "comp-use-copy" => {
            let (id, path) = split2(arg);
            app.import_component(&id, PathBuf::from(path));
        }
        "comp-use" => {
            if let Some(up) = components::def(arg).and_then(|d| d.upscaler) {
                app.set_option("env:LARP_UPSCALER", up);
            }
        }
        "comp-remove" => {
            let Some(def) = components::def(arg) else { return };
            let ours = app.component(arg).map(|s| s.origin == Some(components::Origin::Launcher)).unwrap_or(false);
            app.ask(
                format!("Remove {}", def.name),
                if ours {
                    format!("Delete the {} files LLauncher added? Nothing else is touched.", def.name)
                } else {
                    format!("{} came with the build package (or another tool). Delete its files anyway? A FULL reinstall brings them back.", def.name)
                },
                "Remove",
                ConfirmAction::RemoveComponent { id: arg.to_string(), include_package: !ours },
            );
        }
        "comp-remove-all" => app.ask(
            "Remove added components",
            "Delete every file LLauncher installed as a component? Files that came with the build stay.",
            "Remove all",
            ConfirmAction::RemoveAllComponents,
        ),
        "comp-clear-downloads" => {
            let work = app.st.base_cache_dir().join("components");
            app.ask("Clear downloads", "Delete leftover component downloads?", "Delete", ConfirmAction::DeletePaths(vec![work], "component downloads".into()));
        }
        "comp-forget-scan" => {
            app.comp_found.clear();
            app.scan_done = false;
        }

        // ---- saves
        "saves-backup" => app.back_up_saves("manual"),
        "save-wipe" => {
            let linked = crate::core::saves::is_link(std::path::Path::new(arg));
            let users = app.vault_users();
            let shared = if linked {
                format!("\n\nThis folder is linked to the shared save vault: the saves of all {users} linked build(s) are deleted, not just this one. To delete only this build's saves, choose Keep separate first.")
            } else {
                String::new()
            };
            app.ask(
                "Delete saves",
                format!("Delete every save in {arg}?\n\nA zip of them is made first (Saves → Backups), so this can be undone with Restore.{shared}"),
                if linked { "Delete shared saves" } else { "Delete saves" },
                ConfirmAction::WipeSaves(PathBuf::from(arg)),
            )
        }
        "save-prune" => app.ask(
            "Delete old backups",
            "Delete every save backup except the newest 5?",
            "Delete",
            ConfirmAction::PruneSaveBackups,
        ),
        "saves-share" => app.ask(
            "Share saves",
            "Merge every build's save folder into one vault and link each build to it? Each folder is backed up first.",
            "Share",
            ConfirmAction::ShareSaves,
        ),
        "saves-unshare" => app.ask(
            "Stop sharing",
            "Give every linked build its own copy of the saves again?",
            "Stop sharing",
            ConfirmAction::UnlinkAllSaves,
        ),
        "open-vault" => {
            let dir = saves::vault_dir(&app.st);
            let _ = std::fs::create_dir_all(&dir);
            app.open_path(&dir);
        }
        "open-save-backups" => {
            let dir = saves::backups_dir(&app.st);
            let _ = std::fs::create_dir_all(&dir);
            app.open_path(&dir);
        }
        "save-unlink" => app.ask("Keep separate saves", "Give this build its own copy of the saves again?", "Unlink", ConfirmAction::UnlinkSaves(PathBuf::from(arg))),
        "save-share-one" => app.ask(
            "Share this folder",
            "Move this folder's saves into the vault and link it? It is backed up first.",
            "Share",
            ConfirmAction::ShareSaveFolder(PathBuf::from(arg)),
        ),
        "save-restore" => {
            let path = PathBuf::from(arg);
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let target = saves::restore_target(&app.st);
            app.ask(
                "Restore saves",
                format!("Restore {name} into {}? Files with the same name are replaced.", target.display()),
                "Restore",
                ConfirmAction::RestoreSaveBackup(path, name),
            );
        }
        "save-delete" => app.ask("Delete backup", arg.to_string(), "Delete", ConfirmAction::DeleteSaveBackup(PathBuf::from(arg))),
        "pick-export" => app.pick(Pick::SavesExport),
        "pick-import" => app.pick(Pick::SavesImport),
        "saves-export" => {
            app.saves_export = window.global::<Ui>().get_export_path().to_string();
            app.export_saves();
        }
        "saves-import" => {
            app.saves_import = window.global::<Ui>().get_import_path().to_string();
            let path = util::expand_path(app.saves_import.trim());
            if !path.is_file() {
                app.toast_tone("Choose a zip file to import.", 2);
                return;
            }
            let target = saves::restore_target(&app.st);
            app.ask(
                "Import saves",
                format!("Import {} into {}? The current saves are backed up first.", path.display(), target.display()),
                "Import",
                ConfirmAction::ImportSaves(path),
            );
        }

        // ---- settings
        "portable" => {
            if arg == "1" {
                let root = if app.st.prefs.portable_root.trim().is_empty() {
                    app.st.default_portable_root().display().to_string()
                } else {
                    app.st.prefs.portable_root.clone()
                };
                app.ask(
                    "Enable portable mode",
                    format!("Create {root} and keep the launcher's configuration there? Existing settings are copied, not moved."),
                    "Enable",
                    ConfirmAction::EnablePortable(root),
                );
            } else {
                app.disable_portable();
            }
        }
        "pick-icon" => app.pick(Pick::DesktopIcon),
        "game-icon" => app.desktop_icon = crate::default_icon_path(&app.st).display().to_string(),
        "shortcut-create" => {
            let ui = window.global::<Ui>();
            app.st.prefs.desktop_name = ui.get_desktop_name().to_string();
            app.st.prefs.desktop_comment = ui.get_desktop_comment().to_string();
            app.desktop_icon = ui.get_desktop_icon().to_string();
            app.create_shortcut();
        }
        "shortcut-remove" => {
            let existing = desktop::existing_entries(&app.st, &app.st.prefs.desktop_name);
            if !existing.is_empty() {
                let list = existing.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
                app.ask("Remove shortcut", list, "Remove", ConfirmAction::RemoveDesktop(existing));
            }
        }
        "account-default" => app.use_account(None),
        "account-use" => app.use_account(Some(arg.to_string())),
        "account-delete" => {
            let name = app.st.accounts.entries.iter().find(|a| a.slug == arg).map(|a| a.name.clone()).unwrap_or_default();
            app.ask(
                "Delete account",
                format!("Delete “{name}” and its data folder (settings, prefix, saves)? This cannot be undone."),
                "Delete",
                ConfirmAction::DeleteAccount(arg.to_string()),
            );
        }
        "account-create" => {
            let ui = window.global::<Ui>();
            app.accounts_new_name = ui.get_new_account().to_string();
            app.accounts_new_note = ui.get_new_account_note().to_string();
            app.create_account();
        }
        "clear-cache" => {
            let (path, label) = split2(arg);
            let path = PathBuf::from(path);
            let in_use = app.running_ids().iter().any(|id| {
                app.build_dirs(id).map(|(d, c)| path.starts_with(&c) || path.starts_with(&d)).unwrap_or(false)
            });
            if in_use {
                app.toast_tone(format!("A running game uses {label}; stop it first."), 2);
                return;
            }
            let size = app.sizes.get(&path).unwrap_or(0);
            let note = cleanup::items(&app.st).into_iter().find(|i| i.path == path).map(|i| i.note).unwrap_or_default();
            app.ask(
                format!("Delete {label}"),
                format!("{}\n\n{note}\n\nThis frees {}.", path.display(), util::human_bytes(size)),
                "Delete",
                ConfirmAction::ClearCache(path, label),
            );
        }
        "open-cache" => {
            let dir = app.st.cache_dir();
            app.open_path(&dir);
        }
        "open-data" => {
            let dir = app.st.data_dir();
            app.open_path(&dir);
        }
        "open-config" => {
            let dir = app.st.config_dir.clone();
            app.open_path(&dir);
        }
        "edit-env" => {
            let path = app.st.linux_env.clone();
            app.edit_file(&path);
        }
        "reload-all" => {
            app.reload_env();
            app.refresh_catalog();
            app.hw = crate::core::hardware::Hardware::probe();
            app.refresh_components();
            app.rescan_caps();
            app.sync_library_versions();
            app.facts.at = None;
            app.toast("Reloaded config, settings and hardware.");
        }
        "shaders" => app.run_shader_task(arg),
        "larp" => match arg {
            "recommend" => app.run_larp_task("Recommend", vec!["recommend".into()]),
            "zip-logs" => app.run_larp_task("Bundle logs", vec!["zip-logs".into()]),
            _ => {}
        },
        other => log::warn!("unknown UI action {other} ({arg})"),
    }
}

fn act2(app: &mut App, action: &str, id: &str, text: &str) {
    if action == "install-storage" {
        use crate::core::library::Isolation;
        let Some(mode) = Isolation::parse(text) else { return };
        let Some(install) = app.install_by_id(id) else { return };
        match mode {
            Isolation::Separate => app.ask(
                format!("Separate storage for {}", install.name),
                "It gets its own Proton prefix, settings.ini (a copy of the current one), saves and caches, so it can run next to another build and never disturbs the others.\n\nThe prefix is created on its first start. Its saves start empty; share them on the Saves page to continue the same game. The common folders are not changed.",
                "Use separate storage",
                ConfirmAction::SetIsolation(id.to_string(), mode),
            ),
            _ => {
                app.set_isolation(id, mode);
            }
        }
        return;
    }
    let Some(install) = app.st.library.installs.iter_mut().find(|i| i.id == id) else { return };
    match action {
        "install-command" => install.command = text.trim().to_string(),
        "install-env" => install.env = text.to_string(),
        _ => return,
    }
    app.st.save_library();
    app.toast_tone("Saved.", 1);
}

fn set_pref(app: &mut App, key: &str, on: bool) {
    let p = &mut app.st.prefs;
    match key {
        "write_config" => {
            p.write_config = on;
            app.st.save_prefs();
            app.toast_tone(
                if on {
                    "From now on, changes are also written into settings.ini / linux.env."
                } else {
                    "The launcher no longer writes your configuration files (except options that cannot be passed at launch)."
                },
                5,
            );
            return;
        }
        "shallow_clones" => p.shallow_clones = on,
        "auto_components" => p.auto_components = on,
        "notifications" => p.notifications = on,
        "per_build_profiles" => {
            p.per_build_profiles = on;
            // Start from what is in use now, so nothing changes on the switch.
            if on {
                let current = p.overrides.clone();
                if let Some(id) = app.st.library.active.clone()
                    && let Some(i) = app.st.library.installs.iter_mut().find(|i| i.id == id) {
                        i.profile = Some(current);
                    }
                app.st.save_library();
            }
        }
        "all_flavors" => {
            app.updates_all_flavors = on;
            p.all_flavors = on;
        }
        "auto_check_updates" => p.auto_check_updates = on,
        "keep_downloads" => p.keep_downloads = on,
        "portwatch_auto" => p.portwatch_auto = on,
        "save_auto_backup" => p.save_auto_backup = on,
        "animations" => p.animations = on,
        "pass_game_arg" => p.pass_game_arg = on,
        "tray_enabled" => p.tray_enabled = on,
        "minimize_to_tray" => p.minimize_to_tray = on,
        _ => return,
    }
    app.st.save_prefs();
}

fn text_changed(app: &mut App, field: &str, value: &str) {
    match field {
        "game-exe" => {
            let v = value.trim();
            app.st.prefs.game_exe = v.to_string();
            app.st.save_prefs();
            app.facts.at = None;
            if !v.is_empty() && app.st.game_exe().is_none() {
                app.toast_tone("That path does not point at the game executable.", 2);
            }
        }
        "console" => {
            app.st.prefs.console = if value == "auto" { String::new() } else { value.to_string() };
            app.st.save_prefs();
        }
        "stream-budget" => {
            app.st.prefs.stream_budget = value.trim().to_string();
            app.st.save_prefs();
        }
        "card-budget" => {
            app.st.prefs.card_budget = value.trim().to_string();
            app.st.save_prefs();
        }
        "options-query" => app.options_query = value.to_string(),
        "log-query" => app.log_query = value.to_string(),
        "build-query" => app.build_query = value.to_string(),
        "help-query" => app.help_query = value.to_string(),
        "new-source" => app.new_source = value.to_string(),
        "custom-var" => app.custom_var = value.to_string(),
        "custom-var-value" => app.custom_value = value.to_string(),
        "channel" => {
            app.st.prefs.channel = match value {
                "Test builds" => state::Channel::Test,
                "Everything" => state::Channel::All,
                _ => state::Channel::Stable,
            };
            app.st.save_prefs();
        }
        "pw-interval" => {
            if let Some(min) = value.split_whitespace().next().and_then(|n| n.parse::<u64>().ok()) {
                let min = if value.contains("hour") { min * 60 } else { min };
                app.st.prefs.portwatch_interval_min = min.clamp(5, 1_440);
                app.st.save_prefs();
                app.portwatch_next = app.st.prefs.portwatch_last + app.st.prefs.portwatch_interval_min * 60;
            }
        }
        "pw-query" => {
            app.portwatch_query = value.to_string();
            app.st.prefs.pw_query = value.to_string();
            app.st.save_prefs();
        }
        "pw-gpu" => {
            app.portwatch_gpu = value.to_lowercase();
            app.st.prefs.pw_gpu = app.portwatch_gpu.clone();
            app.st.save_prefs();
        }
        "pw-tier" => {
            app.portwatch_tier = value.to_lowercase();
            app.st.prefs.pw_tier = app.portwatch_tier.clone();
            app.st.save_prefs();
        }
        "pw-sort" => {
            app.portwatch_sort = match value {
                "Lab score" => "lab",
                "Frame rate" => "fps",
                "Stars" => "stars",
                "Commits this week" => "activity",
                _ => "rank",
            }
            .into();
            app.st.prefs.pw_sort = app.portwatch_sort.clone();
            app.st.save_prefs();
        }
        "github-token" => {
            app.st.prefs.github_token = value.trim().to_string();
            builds::set_token(&app.st.prefs.github_token);
            app.st.save_prefs();
            app.toast_tone("GitHub token saved.", 1);
        }
        "portable-root" => {
            app.st.prefs.portable_root = value.trim().to_string();
            app.st.save_prefs();
        }
        "ui-scale" => {
            if let Ok(v) = value.parse::<f32>() {
                app.st.prefs.ui_scale = (v * 20.0).round() / 20.0;
                app.st.save_prefs();
                app.toast_tone("Interface scale saved; it applies at the next start.", 5);
            }
        }
        "effects" => {
            if let Ok(v) = value.parse::<f32>() {
                app.st.prefs.effects = (v.clamp(0.0, 1.5) * 10.0).round() / 10.0;
                app.st.save_prefs();
            }
        }
        "shader-jobs" => {
            if let Ok(v) = value.parse::<u32>() {
                app.shader_jobs = v.clamp(1, 64);
                app.st.prefs.shader_jobs = app.shader_jobs;
                app.st.save_prefs();
            }
        }
        _ => {}
    }
}
