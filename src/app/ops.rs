//! What the launcher does: launching, installing, library, saves, accounts…
//! Ported from the egui pages, with the launcher-profile rules applied.

use std::path::{Path, PathBuf};

use crate::core::{
    builds::{self, Kind},
    cleanup, components,
    components::Source as CompSource,
    desktop, launch,
    library::{self, Install, InstallKind, Isolation, Layout, Origin},
    platform::Os,
    portwatch, presets,
    procs::{self, Task, TaskMsg},
    saves, smart, state, util,
};

use super::{AfterTask, App, ConfirmAction, GameSession, Pick, SideGame};

impl App {
    // ------------------------------------------------------------------
    // Builds and launching
    // ------------------------------------------------------------------

    /// Make a library build the one the launcher works on and starts.
    /// On Linux, give a Windows-only Larp build the linux/ scripts it needs
    /// (copied from another installed Larp build). False when it cannot run:
    /// the reason has been reported.
    pub fn ensure_linux_scripts(&mut self, root: &std::path::Path) -> bool {
        if self.st.os != crate::platform::Os::Linux {
            return true;
        }
        match library::borrow_linux_scripts(root, &self.st.library.installs) {
            Ok(None) => true,
            Ok(Some(from)) => {
                self.toast_tone(
                    format!("This build ships no Linux scripts; added linux/ from {} so it starts through Proton.", crate::procs::home_relative(&from)),
                    5,
                );
                self.facts.at = None;
                true
            }
            Err(e) => {
                self.report_error("This build has no Linux launcher scripts", e);
                false
            }
        }
    }

    pub fn activate_install(&mut self, id: &str) {
        let Some(install) = self.st.library.installs.iter().find(|i| i.id == id).cloned() else { return };
        if self.game.is_some() {
            self.toast_tone("Stop the game before switching builds.", 2);
            return;
        }
        if self.side_games.iter().any(|g| g.id == install.id) {
            self.toast_tone(format!("{} is running next to the launcher; stop it before making it the active build.", install.name), 2);
            return;
        }
        if self.st.prefs.per_build_profiles {
            let current = self.st.prefs.overrides.clone();
            if let Some(old) = self.st.library.active.clone()
                && let Some(i) = self.st.library.installs.iter_mut().find(|i| i.id == old) {
                    i.profile = Some(current);
                }
            self.st.library.active = Some(install.id.clone());
            if let Some(p) = install.profile.clone()
                && (!p.is_empty() || self.st.prefs.overrides.is_empty())
            {
                self.st.prefs.overrides = p;
            }
            self.st.save_library();
            self.st.save_prefs();
        }
        self.st.library.active = Some(install.id.clone());
        self.st.save_library();
        if install.layout == Layout::Larp && self.st.os == crate::platform::Os::Linux {
            // Quietly prepare a Windows-only package now; a missing donor is
            // reported when the game is started.
            if let Ok(Some(from)) = library::borrow_linux_scripts(&install.path, &self.st.library.installs) {
                self.toast_tone(format!("Added Linux scripts from {} to this Windows-only build.", crate::procs::home_relative(&from)), 5);
            }
        }
        self.st.set_root(install.path.clone());
        self.refresh_catalog();
        self.reload_env();
        self.facts.at = None;
        self.sizes.invalidate();
        self.refresh_components();
        self.verify_exe();
        self.rescan_caps();
        self.refresh_saves(true);
        self.toast(format!("Active build: {} ({}, {}).", install.name, install.layout.label(), install.isolation.label()));
    }

    // ------------------------------------------------------------------
    // Several builds side by side
    // ------------------------------------------------------------------

    /// Ids of builds whose game is running now.
    pub fn running_ids(&self) -> Vec<String> {
        let mut out: Vec<String> = self.side_games.iter().map(|g| g.id.clone()).collect();
        for (id, _) in &self.external_games {
            if !out.contains(id) {
                out.push(id.clone());
            }
        }
        if self.game.is_some()
            && let Some(id) = &self.st.library.active {
                out.push(id.clone());
            }
        out
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.running_ids().iter().any(|r| r == id)
    }

    /// Game data and cache folders of a build (data, cache).
    pub fn build_dirs(&self, id: &str) -> Option<(PathBuf, PathBuf)> {
        let i = self.install_by_id(id)?;
        Some((self.st.build_data_dir(&i), self.st.build_cache_dir(&i)))
    }

    /// A running build that would share the data or caches of `id`.
    fn clash_with_running(&self, id: &str) -> Option<(String, &'static str)> {
        let (data, cache) = self.build_dirs(id)?;
        for other in self.running_ids() {
            if other == id {
                continue;
            }
            let Some((od, oc)) = self.build_dirs(&other) else { continue };
            let name = self.install_by_id(&other).map(|i| i.name).unwrap_or(other.clone());
            if od == data {
                return Some((name, "Proton prefix, settings.ini and saves"));
            }
            if oc == cache {
                return Some((name, "shader caches"));
            }
            // Separate folders can still share saves through the vault link.
            let mine: Vec<PathBuf> = saves::saves_under(&data).iter().map(|p| saves::real_path(p)).collect();
            if saves::saves_under(&od).iter().any(|p| mine.contains(&saves::real_path(p))) {
                return Some((name, "saves (both are linked to the shared save vault)"));
            }
        }
        None
    }

    /// Any game is running: the active one, one alongside, or one started
    /// outside the launcher. Save folders must not move under it.
    pub fn any_game_running(&self) -> bool {
        self.game.is_some() || !self.side_games.is_empty() || !self.external_games.is_empty()
    }

    /// Refuse a save operation while a game may be writing saves.
    fn saves_busy(&mut self) -> bool {
        if self.any_game_running() {
            self.toast_tone("Close every running game first: it may be writing these saves right now.", 2);
            return true;
        }
        false
    }

    /// How many save folders are linked to the vault (builds that share it).
    pub fn vault_users(&self) -> usize {
        self.save_info.locations.iter().filter(|l| l.linked).count()
    }

    /// Start a build that is not the active one, next to whatever runs.
    pub fn start_side(&mut self, id: &str) {
        if self.st.library.active.as_deref() == Some(id) {
            self.start_game();
            return;
        }
        let Some(install) = self.install_by_id(id) else { return };
        self.st.prepare_build_cache(&install);
        if self.is_running(id) {
            self.toast_tone(format!("{} is already running.", install.name), 2);
            return;
        }
        if install.layout == Layout::Larp && install.command.trim().is_empty() && !self.ensure_linux_scripts(&install.path) {
            return;
        }
        if let Some((other, what)) = self.clash_with_running(id) {
            self.ask(
                format!("{} cannot run next to {other} yet", install.name),
                format!(
                    "Both use the same {what}. Two games writing the same prefix, settings and saves at once can corrupt them.\n\nGive {} separate storage and start it? It gets its own Proton prefix (set up on the first start), its own settings.ini (a copy of the current one) and its own saves and caches. Saves can be shared again through the vault on the Saves page. Nothing of the other build is changed.",
                    install.name
                ),
                "Use separate storage and start",
                ConfirmAction::IsolateAndStart(id.to_string()),
            );
            return;
        }
        let Some(mut st) = self.st.scoped_to(id) else { return };
        // Like the active build, a separate build's own saves get a snapshot
        // before it starts (linked folders are covered by the vault backup).
        if self.st.prefs.save_auto_backup && install.isolation == Isolation::Separate {
            for loc in saves::discover(&self.st).iter().filter(|l| l.exists && !l.linked && l.saves.starts_with(st.data_dir())) {
                let _ = saves::backup_location(&self.st, loc);
            }
        }
        if self.needs_setup(&st, &install) {
            if self.task_running() {
                self.toast_tone("Another task is still running; wait for it, then start the build again.", 2);
                return;
            }
            self.toast_tone(format!("Setting up {}'s own Proton prefix first…", install.name), 5);
            let script = st.setup_script();
            self.script_task_in(&st, &format!("Setup {}", install.name), script, Vec::new(), Some(AfterTask::StartAfterSetup(Some(id.to_string()))), false);
            return;
        }
        if self.st.prefs.per_build_profiles
            && let Some(p) = install.profile.clone() {
                st.prefs.overrides = p;
            }
        if !install.layout.runnable() && install.command.trim().is_empty() {
            self.report_error(format!("{} cannot be started", install.name), "Its folder has no known start script or program. Set a start command in its details.");
            return;
        }
        let generic = install.layout != Layout::Larp || !install.command.trim().is_empty();
        let planned = if generic { launch::plan_generic(&st, &self.env, &install) } else { launch::plan(&st, &self.env) }
            .map(|p| launch::apply_wrapper(p, &install.wrapper));
        if !install.pre_launch.trim().is_empty() && !self.run_hook_script(id, &install.pre_launch) {
            return;
        }
        match planned.and_then(|plan| GameSession::start(plan, self.waker.clone())) {
            Ok(mut session) => {
                session.post = install.post_launch.clone();
                self.side_games.push(SideGame { id: id.to_string(), name: install.name.clone(), session });
                self.st.prefs.show_log = true;
                self.toast_tone(format!("{} started next to the active build ({}).", install.name, install.isolation.label()), 5);
            }
            Err(err) => self.report_error(format!("Could not start {}", install.name), err),
        }
    }

    pub fn stop_side(&mut self, id: &str) {
        if let Some(side) = self.side_games.iter_mut().find(|g| g.id == id) {
            side.session.stopped_by_user = true;
            side.session.runner.stop();
            let group = side.session.runner.group();
            self.kill_queue.push((group, std::time::Instant::now()));
        }
    }

    /// Change where a build keeps its data and caches. Nothing is deleted:
    /// the old folders stay until removed under Settings → Storage.
    pub fn set_isolation(&mut self, id: &str, mode: Isolation) -> bool {
        let Some(install) = self.install_by_id(id) else { return false };
        if install.isolation == mode {
            return true;
        }
        if self.is_running(id) {
            self.toast_tone(format!("Stop {} before changing its storage.", install.name), 2);
            return false;
        }
        let shared_data = self.st.base_data_dir();
        if let Some(i) = self.st.library.installs.iter_mut().find(|i| i.id == id) {
            i.isolation = mode;
        }
        self.st.save_library();
        let Some(updated) = self.install_by_id(id) else { return false };
        let mut note = String::new();
        if mode == Isolation::Separate {
            // Start from the user's current settings, not the game's defaults.
            let new_data = self.st.build_data_dir(&updated);
            let copied = copy_settings_files(&shared_data.join("data"), &new_data.join("data"));
            note = format!(
                " It starts with a copy of settings.ini ({copied} file(s)); the Proton prefix is created on its first start (or run Tools → Run setup.sh). Its saves start empty; share them on the Saves page to continue the same game."
            );
        }
        if self.st.library.active.as_deref() == Some(id) {
            self.refresh_catalog();
            self.facts.at = None;
            self.rescan_caps();
            self.refresh_saves(true);
        }
        self.sizes.invalidate();
        self.toast_tone(format!("{} now uses {}.{note}", updated.name, mode.label()), 5);
        true
    }

    /// Shader translation, warmed pipelines and other caches of one build.
    pub fn build_cache_items(&self, id: &str) -> Vec<(String, PathBuf, &'static str)> {
        let Some((_, cache)) = self.build_dirs(id) else { return Vec::new() };
        [
            ("Translated shaders", "shaders", "the slow first start runs again"),
            ("Warmed pipelines", "pipelines", "scenes stutter once while they recompile"),
            ("DirectStorage cache", "dstorage", "assets are read from the archives again"),
            ("Decoded images", "images", "rebuilt while playing"),
        ]
        .into_iter()
        .map(|(label, sub, note)| (label.to_string(), cache.join(sub), note))
        .filter(|(_, p, _)| p.exists())
        .collect()
    }

    /// Ask before clearing a build's shader (and optionally all) caches.
    pub fn ask_clear_build_caches(&mut self, id: &str, shaders_only: bool) {
        let Some(install) = self.install_by_id(id) else { return };
        let items: Vec<_> = self
            .build_cache_items(id)
            .into_iter()
            .filter(|(l, _, _)| !shaders_only || l.contains("shaders") || l.contains("pipelines"))
            .collect();
        if items.is_empty() {
            self.toast_tone(format!("{} has no caches to clear.", install.name), 5);
            return;
        }
        let shared_with: Vec<String> = self
            .st
            .library
            .installs
            .iter()
            .filter(|i| i.id != id && self.st.build_cache_dir(i) == self.st.build_cache_dir(&install))
            .map(|i| i.name.clone())
            .collect();
        let size: u64 = items.iter().map(|(_, p, _)| self.sizes.get(p).unwrap_or(0)).sum();
        let lines: Vec<String> = items.iter().map(|(l, p, n)| format!("• {l}: {} ({n})", p.display())).collect();
        self.ask(
            format!("Clear caches of {}", install.name),
            format!(
                "{}\n\nFrees about {}. Saves and settings are not touched.{}",
                lines.join("\n"),
                util::human_bytes(size),
                if shared_with.is_empty() { String::new() } else { format!("\n\nThese caches are shared with: {}.", shared_with.join(", ")) }
            ),
            "Clear",
            ConfirmAction::ClearBuildCaches(id.to_string(), items.into_iter().map(|(_, p, _)| p).collect()),
        );
    }

    // ------------------------------------------------------------------
    // Sessions, crashes, updates, saves copy, cleanup
    // ------------------------------------------------------------------

    /// A game ended: keep its frame-rate statistics and explain a crash.
    pub fn finish_session(&mut self, id: &str, session: GameSession) {
        let install = self.install_by_id(id);
        let name = install.as_ref().map(|i| i.name.clone()).unwrap_or_else(|| "Game".into());
        let now = util::now_secs();
        let secs = session.runner.started.elapsed().as_secs();
        if !id.is_empty() {
            self.st.prefs.last_played.insert(id.to_string(), now);
        }
        let settings = self.session_settings();
        if let Some((avg, low, max, samples)) = crate::core::perf::summarize(&session.fps) {
            self.st.prefs.sessions.push(crate::core::perf::Session {
                build_id: id.to_string(),
                build_name: name.clone(),
                version: install.as_ref().map(|i| i.version.clone()).unwrap_or_default(),
                at: now,
                secs,
                avg,
                low,
                max,
                samples,
                settings: settings.clone(),
                exit: session.failed.clone().unwrap_or_else(|| "ok".into()),
                bench: session.bench_until.is_some(),
            });
            if session.bench_until.is_some() {
                self.toast_tone(format!("Benchmark of {name}: {avg:.0} fps average, {low:.0} in the slowest 5%."), 1);
            }
            let len = self.st.prefs.sessions.len();
            if len > 200 {
                self.st.prefs.sessions.drain(..len - 200);
            }
        }
        self.st.save_prefs();
        if let Some(why) = &session.failed {
            let tail: Vec<String> = session.tail.iter().rev().take(40).rev().cloned().collect();
            let profile: Vec<String> = self.st.prefs.overrides.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let report = format!(
                "Build: {name} {}\nStorage: {}\nEnded: {why} after {}\nGPU: {}\nSettings: {settings}\nLauncher profile: {}\nLaunch: {}\n\nLast output:\n{}",
                install.as_ref().map(|i| i.version.as_str()).unwrap_or(""),
                install.as_ref().map(|i| i.isolation.label()).unwrap_or("shared storage"),
                util::duration_text(secs),
                self.hw.primary_gpu().map(|g| g.short_name()).unwrap_or_default(),
                if profile.is_empty() { "none".into() } else { profile.join(" ") },
                self.last_launch.clone().unwrap_or_default(),
                tail.join("\n")
            );
            self.notify(&format!("{name} stopped unexpectedly"), why);
            self.report_error(format!("{name} stopped unexpectedly ({why})"), report);
        }
    }

    /// The settings that matter for comparing sessions.
    pub fn session_settings(&self) -> String {
        let get = |k: &str| self.effective(k).unwrap_or_else(|| "default".into());
        let res = self.effective_ini("resolution").unwrap_or_else(|| "default".into());
        format!(
            "{res} · {} {} · {} {} · cap {}",
            get("LARP_UPSCALER"),
            get("LARP_UPSCALER_SCALE"),
            get("LARP_FRAME_GENERATION"),
            get("LARP_FRAME_GENERATOR"),
            get("LARP_FRAME_RATE")
        )
    }

    /// Ask every source that has an installed release for its newest one.
    pub fn check_library_updates(&mut self) {
        let ids: Vec<String> = self
            .st
            .library
            .sources
            .iter()
            .filter(|s| {
                s.auto_download
                    || self
                        .st
                        .library
                        .installs
                        .iter()
                        .any(|i| i.source == s.id && matches!(i.kind, InstallKind::Release { .. }))
            })
            .map(|s| s.id.clone())
            .collect();
        for id in ids {
            self.fetch_source(&id);
        }
        self.library_checked = Some(std::time::Instant::now());
    }

    /// The newest release of this build's source, when it is newer and not installed yet.
    pub fn library_update(&self, install: &Install) -> Option<String> {
        let InstallKind::Release { tag, .. } = &install.kind else { return None };
        let Some(Ok(releases)) = self.source_releases.get(&install.source) else { return None };
        let newest = releases
            .iter()
            .filter(|r| !r.draft && self.source_channel_ok(&install.source, r))
            .find(|r| self.best_asset(r, None).is_some())?;
        if &newest.tag_name == tag {
            return None;
        }
        let have = self.st.library.installs.iter().any(|i| {
            i.source == install.source && matches!(&i.kind, InstallKind::Release { tag: t, .. } if *t == newest.tag_name)
        });
        // Only the newest installed copy of a source offers the update.
        let newer_installed = self.st.library.installs.iter().any(|i| i.source == install.source && i.id != install.id && i.added > install.added);
        (!have && !newer_installed).then(|| newest.tag_name.clone())
    }

    /// Install the newest release of this build's source next to it. The old
    /// version stays in the library, so going back is "Use this build".
    pub fn update_install(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        let was_active = self.st.library.active.as_deref() == Some(id);
        if was_active && self.game.is_some() {
            self.toast_tone("Stop the game before updating the build it runs.", 2);
            return;
        }
        self.updating.insert(install.source.clone(), was_active);
        if self.source_releases.get(&install.source).map(|r| r.is_ok()).unwrap_or(false) {
            self.install_latest(&install.source);
        } else {
            self.pending_installs.insert(install.source.clone());
            self.fetch_source(&install.source);
        }
    }

    /// Ask before copying the common saves into a build with separate storage.
    pub fn ask_copy_saves(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        if install.isolation != Isolation::Separate {
            self.toast_tone("Only a build with separate storage has its own saves.", 2);
            return;
        }
        self.ask(
            format!("Copy saves into {}", install.name),
            "Copy the saves of the common folder into this build's own save folder?\n\nIf it already has saves, they are zipped into the save backups first. The common saves are not changed.",
            "Copy saves",
            ConfirmAction::CopySavesInto(id.to_string()),
        );
    }

    pub fn copy_saves_into(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        if self.is_running(id) {
            self.toast_tone(format!("Stop {} first.", install.name), 2);
            return;
        }
        if self.saves_busy() {
            return;
        }
        let from_root = self.st.base_data_dir().join("data");
        let to_root = self.st.build_data_dir(&install).join("data");
        // A build linked to the vault already sees the shared saves; copying
        // would clear the vault and copy onto itself.
        let linked: Vec<PathBuf> = saves::saves_under(&self.st.build_data_dir(&install)).into_iter().filter(|p| saves::is_link(p)).collect();
        if !linked.is_empty() {
            self.toast_tone(format!("{} already uses the shared save vault, so it sees those saves. Choose Keep separate on the Saves page first to give it its own copy.", install.name), 2);
            return;
        }
        let mut copied = 0usize;
        let mut backups = Vec::new();
        let mut errors = Vec::new();
        for src in find_named_dirs(&from_root, "saves", 2).into_iter().chain(find_named_dirs(&from_root, "storage", 2)) {
            let Ok(rel) = src.strip_prefix(&from_root) else { continue };
            let dest = to_root.join(rel);
            if saves::is_link(&dest) || saves::real_path(&src) == saves::real_path(&dest) {
                continue;
            }
            if dest.is_dir() && std::fs::read_dir(&dest).map(|mut d| d.next().is_some()).unwrap_or(false) {
                match saves::wipe(&self.st, &dest) {
                    Ok((zip, _)) => backups.push(zip.file_name().unwrap_or_default().to_string_lossy().to_string()),
                    Err(e) => {
                        errors.push(e);
                        continue;
                    }
                }
            }
            match copy_tree(&src, &dest) {
                Ok(n) => copied += n,
                Err(e) => errors.push(e),
            }
        }
        self.refresh_saves(true);
        if !errors.is_empty() {
            self.report_error("Could not copy every save", errors.join("\n\n"));
        } else if copied == 0 {
            self.toast_tone("The common folder has no saves to copy.", 2);
        } else {
            self.toast(format!(
                "Copied {copied} save files into {}.{}",
                install.name,
                if backups.is_empty() { String::new() } else { format!(" Its previous saves were backed up ({}).", backups.join(", ")) }
            ));
        }
    }

    /// Clear shader caches of builds that were not played for the chosen
    /// number of days, caches of versions they have moved past, and old
    /// leftover downloads. Runs at most once a day. The scan is cheap and
    /// stays here; the deleting runs on a worker so the window never stalls.
    pub fn auto_clean(&mut self, force: bool) {
        let days = self.st.prefs.auto_clean_days;
        let now = util::now_secs();
        if self.clean_rx.is_some() || days == 0 || (!force && now.saturating_sub(self.st.prefs.last_auto_clean) < 86_400) {
            return;
        }
        self.st.prefs.last_auto_clean = now;
        self.st.save_prefs();
        let limit = days as u64 * 86_400;
        let running = self.running_ids();
        let installs = self.st.library.installs.clone();
        let mut dirs: Vec<(PathBuf, String)> = Vec::new();
        let mut done_dirs: Vec<PathBuf> = Vec::new();
        for i in &installs {
            let cache = self.st.build_cache_dir(i);
            if done_dirs.contains(&cache) {
                continue;
            }
            // Every build sharing this cache must be idle and unplayed for long enough.
            let users: Vec<&Install> = installs.iter().filter(|o| self.st.build_cache_dir(o) == cache).collect();
            let busy = users.iter().any(|u| running.contains(&u.id));
            let last = users.iter().map(|u| self.st.prefs.last_played.get(&u.id).copied().unwrap_or(u.added)).max().unwrap_or(0);
            done_dirs.push(cache.clone());
            if !busy && now.saturating_sub(last) >= limit {
                dirs.push((cache.clone(), i.name.clone()));
            }
        }
        // Old version folders of builds that update in place.
        let builds = self.build_uses(now);
        for c in cleanup::candidates(&self.st.base_cache_dir(), &builds, now) {
            if c.label.contains("(old version") && c.score < 0.2 * (-(days as f64) / 14.0).exp() + 1e-9 && !dirs.iter().any(|d| d.0 == c.path) {
                dirs.push((c.path, c.label));
            }
        }
        let dl = self.st.library_dir().join(".downloads");
        let (tx, rx) = std::sync::mpsc::channel();
        self.clean_rx = Some(rx);
        std::thread::spawn(move || {
            let mut freed = 0u64;
            let mut cleared = Vec::new();
            for (dir, name) in dirs {
                let mut b = 0;
                for sub in ["shaders", "pipelines"] {
                    let p = dir.join(sub);
                    if p.exists()
                        && let Ok(n) = cleanup::delete(&p)
                    {
                        b += n;
                    }
                }
                if b > 0 {
                    freed += b;
                    cleared.push(name);
                }
            }
            // Library downloads kept by "keep downloads": only the newest 3.
            if let Ok(entries) = std::fs::read_dir(&dl) {
                let mut files: Vec<(u64, PathBuf)> = entries
                    .flatten()
                    .filter(|e| e.path().is_file())
                    .map(|e| {
                        let t = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
                        (t, e.path())
                    })
                    .collect();
                files.sort_by_key(|f| std::cmp::Reverse(f.0));
                for (_, p) in files.into_iter().skip(3) {
                    freed += std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    let _ = std::fs::remove_file(p);
                }
            }
            let _ = tx.send((freed, cleared, super::CleanKind::Daily { forced: force }));
        });
    }

    /// How each build has been used, for smart cleanup's ranking.
    pub fn build_uses(&self, now: u64) -> Vec<cleanup::BuildUse> {
        let running = self.running_ids();
        let month = now.saturating_sub(30 * 86_400);
        self.st
            .library
            .installs
            .iter()
            .map(|i| cleanup::BuildUse {
                id: i.id.clone(),
                name: i.name.clone(),
                cache: self.st.build_cache_dir(i),
                last: self.st.prefs.last_played.get(&i.id).copied().unwrap_or(i.added),
                plays30: self.st.prefs.sessions.iter().filter(|s| s.build_id == i.id && s.at >= month).count() as u32,
                protected: running.contains(&i.id) || self.st.library.active.as_deref() == Some(i.id.as_str()),
            })
            .collect()
    }

    /// Keep the minimum free space on the cache drive: when it runs low,
    /// clear the rebuildable caches least likely to be used again (removed
    /// builds, old versions, then builds by recency and frequency of play)
    /// until enough is free. Never the active or a running build, never
    /// saves, settings or prefixes.
    pub fn smart_clean(&mut self, force: bool) {
        self.smart_clean_at = Some(std::time::Instant::now());
        if self.clean_rx.is_some() {
            return;
        }
        let base = self.st.base_cache_dir();
        let want = self.st.prefs.min_free_gb.max(if force { 1 } else { 0 }) as u64 * 1024 * 1024 * 1024;
        let free = crate::core::disk::free_space(&base).unwrap_or(u64::MAX);
        if want == 0 || (!force && free >= want) {
            return;
        }
        let now = util::now_secs();
        let cands = cleanup::candidates(&base, &self.build_uses(now), now);
        if cands.is_empty() {
            if force {
                self.toast_tone("No unused build caches to clear; the active build's caches are kept.", 5);
            }
            return;
        }
        // Forced from the button: clear everything not needed soon (below the
        // reuse line); automatic: only as much as the minimum needs.
        let (cands, need) = if force {
            (cands.into_iter().filter(|c| c.score < 0.35).collect::<Vec<_>>(), u64::MAX)
        } else {
            (cands, want.saturating_sub(free))
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.clean_rx = Some(rx);
        std::thread::spawn(move || {
            let (freed, cleaned) = cleanup::free_space(&cands, need);
            let _ = tx.send((freed, cleaned, super::CleanKind::Smart { forced: force }));
        });
    }

    /// A cleanup worker finished.
    pub fn poll_clean(&mut self) {
        let Some(rx) = &self.clean_rx else { return };
        let (freed, cleaned, kind) = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => (0, Vec::new(), super::CleanKind::Daily { forced: false }),
        };
        self.clean_rx = None;
        self.sizes.invalidate();
        let list = |v: &[String]| {
            let mut t = v.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            if v.len() > 3 {
                t.push_str(&format!(" and {} more", v.len() - 3));
            }
            t
        };
        match kind {
            super::CleanKind::Daily { forced } => {
                let days = self.st.prefs.auto_clean_days;
                if freed > 0 {
                    self.toast_tone(
                        format!(
                            "Automatic cleanup freed {}{}.",
                            util::human_bytes(freed),
                            if cleaned.is_empty() { String::new() } else { format!(" (shader caches of {} unplayed for {days}+ days)", list(&cleaned)) }
                        ),
                        5,
                    );
                } else if forced {
                    self.toast_tone("Nothing to clean up right now.", 5);
                }
            }
            super::CleanKind::Smart { forced } => {
                if freed > 0 {
                    self.toast_tone(format!("Smart cleanup freed {} from caches unlikely to be used soon: {}.", util::human_bytes(freed), list(&cleaned)), 5);
                } else if forced {
                    self.toast_tone("Nothing to free: every build cache is in regular use.", 5);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Housekeeping, safety and small features
    // ------------------------------------------------------------------

    /// A build with separate storage whose Proton prefix does not exist yet.
    pub fn needs_setup(&self, st: &state::State, install: &Install) -> bool {
        Os::detect() == Os::Linux
            && install.layout == Layout::Larp
            && install.isolation == Isolation::Separate
            && !st.data_dir().join("pfx").join("system.reg").is_file()
            && st.setup_script().is_file()
    }

    /// Periodic work: forced stops, games running outside the launcher,
    /// benchmark ends, disk space while playing, scheduled backups.
    pub fn housekeeping(&mut self) {
        let now = std::time::Instant::now();
        // A stop that did not end the game within 10 seconds is forced.
        let due: Vec<u32> = self.kill_queue.iter().filter(|(_, t)| t.elapsed().as_secs() >= 10).map(|(g, _)| *g).collect();
        if !due.is_empty() {
            for g in &due {
                procs::kill_group(*g);
            }
            self.kill_queue.retain(|(g, _)| !due.contains(g));
        }
        let due: Vec<u32> = self.kill_pids.iter().filter(|(_, t)| t.elapsed().as_secs() >= 10).map(|(p, _)| *p).collect();
        if !due.is_empty() {
            for p in &due {
                if procs::game_processes().iter().any(|g| g.pid == *p) {
                    procs::terminate(*p, true);
                }
            }
            self.kill_pids.retain(|(p, _)| !due.contains(p));
        }
        if let Some(until) = self.game.as_ref().and_then(|g| g.bench_until)
            && now >= until
            && !self.game.as_ref().map(|g| g.stopped_by_user).unwrap_or(true) {
                self.stop_game();
            }
        if self.external_at.map(|t| t.elapsed().as_secs() >= 5).unwrap_or(true) {
            self.external_at = Some(now);
            self.refresh_external();
        }
        let playing = self.game.is_some() || !self.side_games.is_empty();
        if playing && self.disk_at.map(|t| t.elapsed().as_secs() >= 60).unwrap_or(true) {
            self.disk_at = Some(now);
            let low = [self.st.cache_dir(), self.st.data_dir()]
                .iter()
                .filter_map(|p| crate::core::disk::free_space(p).map(|f| (p.clone(), f)))
                .find(|(_, f)| *f < 3 * 1024 * 1024 * 1024);
            if let Some((p, f)) = low {
                if !self.disk_warned {
                    self.disk_warned = true;
                    let msg = format!("Only {} free on the drive of {}. Shader caches and saves need room; free some space.", util::human_bytes(f), p.display());
                    self.notify("Disk almost full", &msg);
                    self.toast_tone(msg, 3);
                }
            } else {
                self.disk_warned = false;
            }
        }
        self.scheduled_backup();
    }

    /// Match larp processes to library builds; the ones this launcher does
    /// not track are "running outside the launcher".
    pub fn refresh_external(&mut self) {
        let mut ours: Vec<u32> = self.side_games.iter().map(|g| g.session.runner.group()).collect();
        if let Some(g) = &self.game {
            ours.push(g.runner.group());
        }
        ours.extend(self.kill_queue.iter().map(|(g, _)| *g));
        let mut found: Vec<(String, Vec<procs::GameProc>)> = Vec::new();
        for p in procs::game_processes() {
            if ours.contains(&p.group) || p.ancestors.iter().any(|a| ours.contains(a)) {
                continue;
            }
            let install = self.st.library.installs.iter().find(|i| {
                let path = i.path.to_string_lossy();
                let wine = format!("Z:{}", path.replace('/', "\\"));
                (!path.is_empty() && (p.cwd.starts_with(&i.path) || p.cmdline.contains(path.as_ref()) || p.cmdline.contains(&wine)))
                    || p.data_dir.as_ref().map(|d| *d == self.st.build_data_dir(i) && i.isolation == Isolation::Separate).unwrap_or(false)
            });
            let id = install.map(|i| i.id.clone()).or_else(|| self.st.library.active.clone()).unwrap_or_default();
            match found.iter_mut().find(|(i, _)| *i == id) {
                Some((_, list)) => list.push(p),
                None => found.push((id, vec![p])),
            }
        }
        self.external_games = found;
    }

    /// Stop a game this launcher did not start (or lost track of).
    pub fn stop_external(&mut self, id: &str) {
        let Some((_, procs_list)) = self.external_games.iter().find(|(i, _)| i == id).cloned() else { return };
        // Only the game's own processes: the group of a game started from
        // Steam or a terminal may hold unrelated programs.
        for p in &procs_list {
            procs::terminate(p.pid, false);
            self.kill_pids.push((p.pid, std::time::Instant::now()));
        }
        self.toast_tone("Asked the game to close; it is forced to stop after 10 seconds.", 5);
    }

    /// A desktop notification, when the launcher is not in front.
    pub fn notify(&mut self, title: &str, body: &str) {
        if !self.st.prefs.notifications {
            return;
        }
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("notify-send")
                .args(["--app-name=LLauncher", "--icon=llauncher", title, body])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (title, body);
        }
    }

    /// Notify once per key (e.g. one update tag).
    pub fn notify_once(&mut self, key: &str, title: &str, body: &str) {
        if self.notified.insert(key.to_string()) {
            self.notify(title, body);
        }
    }

    /// Back up saves on a schedule (not while a game runs), and copy every
    /// new backup to a second folder when one is set.
    fn scheduled_backup(&mut self) {
        let hours = self.st.prefs.backup_every_hours;
        if hours == 0 || self.game.is_some() || !self.side_games.is_empty() || !self.external_games.is_empty() {
            return;
        }
        let now = util::now_secs();
        if now.saturating_sub(self.st.prefs.last_scheduled_backup) < hours as u64 * 3600 {
            return;
        }
        self.st.prefs.last_scheduled_backup = now;
        self.st.save_prefs();
        match saves::backup(&self.st, "scheduled") {
            Ok((path, _)) => {
                self.copy_backup(&path);
                self.refresh_saves(true);
            }
            Err(e) if e.contains("nothing") => {}
            Err(e) => self.toast(format!("Scheduled save backup failed: {e}")),
        }
    }

    /// Copy a backup zip to the second backup folder (keeping its newest 30).
    pub fn copy_backup(&mut self, zip: &Path) {
        let dir = self.st.prefs.backup_copy_dir.trim().to_string();
        if dir.is_empty() {
            return;
        }
        let dir = util::expand_path(&dir);
        let Some(name) = zip.file_name() else { return };
        let result = std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(zip, dir.join(name)));
        if let Err(e) = result {
            self.toast(format!("Could not copy the backup to {}: {e}", dir.display()));
            return;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut zips: Vec<(u64, PathBuf)> = entries
                .flatten()
                .filter(|e| e.path().extension().map(|x| x == "zip").unwrap_or(false))
                .map(|e| (e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0), e.path()))
                .collect();
            zips.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, p) in zips.into_iter().skip(30) {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    /// Start the active build for a fixed time and record it as a benchmark.
    pub fn start_benchmark(&mut self) {
        if self.game.is_some() {
            self.toast_tone("Stop the game first; a benchmark starts it fresh.", 2);
            return;
        }
        self.start_game();
        let secs = self.st.prefs.bench_secs.clamp(30, 1800) as u64;
        if let Some(g) = &mut self.game {
            g.bench_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(secs));
            self.toast_tone(
                format!("Benchmark: the game runs for {} and then stops by itself. Play or stand still in the same spot each time to compare fairly.", util::duration_text(secs)),
                5,
            );
        }
    }

    /// Write the launcher profile to a small JSON file others can import.
    pub fn export_profile_file(&mut self, path: &Path) {
        let doc = serde_json::json!({
            "llauncher_profile": 1,
            "values": self.st.prefs.overrides,
            "settings": self.session_settings(),
            "gpu": self.hw.primary_gpu().map(|g| g.short_name()).unwrap_or_default(),
        });
        match serde_json::to_string_pretty(&doc).map_err(|e| e.to_string()).and_then(|t| util::write_text(path, &t).map_err(|e| e.to_string())) {
            Ok(()) => self.toast(format!("Profile exported to {} ({} values).", path.display(), self.st.prefs.overrides.len())),
            Err(e) => self.report_error("Could not export the profile", e),
        }
    }

    /// Read a profile file and ask before using it. Only LARP_* variables
    /// with plain one-line values are accepted.
    pub fn read_profile_file(&mut self, path: &Path) {
        let parsed = util::read_text(path)
            .ok_or_else(|| "the file could not be read".to_string())
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| format!("not a profile file: {e}")))
            .and_then(|v| {
                let values = v.get("values").and_then(|x| x.as_object()).ok_or("the file has no \"values\"")?;
                let mut out = std::collections::BTreeMap::new();
                for (k, val) in values {
                    let Some(val) = val.as_str() else { continue };
                    let key_ok = k.starts_with("LARP_") && k.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
                    let val_ok = val.len() < 200 && !val.contains(['\n', '\r', '\0', '`', '$']);
                    if key_ok && val_ok {
                        out.insert(k.clone(), val.to_string());
                    }
                }
                if out.is_empty() { Err("the file has no usable LARP_ values".to_string()) } else { Ok(out) }
            });
        match parsed {
            Ok(values) => {
                let lines: Vec<String> = values.iter().map(|(k, v)| format!("{k} = {v}")).collect();
                self.profile_import = Some(values);
                self.ask(
                    "Import launcher profile",
                    format!(
                        "Replace the current launcher profile ({} values) with these?\n\n{}\n\nOnly the launcher's own values change; linux.env and settings.ini are not touched.",
                        self.st.prefs.overrides.len(),
                        lines.join("\n")
                    ),
                    "Import",
                    ConfirmAction::ImportProfile,
                );
            }
            Err(e) => self.report_error("Could not import the profile", e),
        }
    }

    /// Remove a deleted build's own data folder. Saves and storage folders are
    /// backed up and kept; only settings, prefix copies, temp and caches go.
    pub fn delete_build_data(&mut self, dir: &Path) {
        let mut kept = Vec::new();
        let mut backups = Vec::new();
        for saves_dir in find_named_dirs(dir, "saves", 4) {
            if saves::is_link(&saves_dir) {
                continue;
            }
            let storage = saves_dir.parent().map(|p| p.join("storage")).filter(|p| p.is_dir());
            let loc = saves::Location {
                key: saves_dir.display().to_string(),
                label: dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                saves: saves_dir.clone(),
                storage,
                exists: true,
                linked: false,
                foreign_link: None,
            };
            if let Ok((zip, _)) = saves::backup_location(&self.st, &loc) {
                self.copy_backup(&zip);
                backups.push(zip.file_name().unwrap_or_default().to_string_lossy().to_string());
            }
            kept.push(saves_dir.display().to_string());
        }
        if kept.is_empty() {
            for storage in find_named_dirs(dir, "storage", 4) {
                kept.push(storage.display().to_string());
            }
        }
        let before = util::dir_size(dir, 8);
        match prune_keeping_saves(dir) {
            Ok(keeps) => {
                let kept_self = keeps || dir.exists();
                let after = util::dir_size(dir, 8);
                let freed = before.saturating_sub(after);
                if kept_self {
                    self.toast_tone(
                        format!(
                            "Deleted {} of extra data from {}.{}",
                            util::human_bytes(freed),
                            dir.display(),
                            if kept.is_empty() {
                                String::new()
                            } else {
                                format!(
                                    " Saves/storage were kept{}.",
                                    if backups.is_empty() { String::new() } else { format!(" and backed up as {}", backups.join(", ")) }
                                )
                            }
                        ),
                        2,
                    );
                } else {
                    self.toast(format!("Removed {} ({}).", dir.display(), util::human_bytes(freed)));
                }
            }
            Err(e) => self.report_error("Could not remove the extra data", e),
        }
        self.sizes.invalidate();
    }

    /// Folders under the launcher's per-build data and cache roots whose build
    /// is no longer in the library.
    pub fn build_leftovers(&self) -> Vec<PathBuf> {
        let known: std::collections::HashSet<&str> = self.st.library.installs.iter().map(|i| i.id.as_str()).collect();
        let mut out = Vec::new();
        // Folders in the library that no build points to: an install or clone
        // that was cancelled or crashed half-way. Not while a task may be
        // writing one right now.
        if !self.task_running() {
            let lib = self.st.library_dir();
            let paths: Vec<PathBuf> = self.st.library.installs.iter().map(|i| i.path.clone()).collect();
            if let Ok(sources) = std::fs::read_dir(&lib) {
                for src in sources.flatten() {
                    let sp = src.path();
                    if !sp.is_dir() || src.file_name().to_string_lossy().starts_with('.') {
                        continue;
                    }
                    if let Ok(children) = std::fs::read_dir(&sp) {
                        for c in children.flatten() {
                            let cp = c.path();
                            if cp.is_dir() && !paths.iter().any(|p| p == &cp || p.starts_with(&cp) || cp.starts_with(p)) {
                                out.push(cp);
                            }
                        }
                    }
                }
            }
            // Downloads that never finished (resumed automatically next time).
            if let Ok(dl) = std::fs::read_dir(lib.join(".downloads")) {
                for f in dl.flatten() {
                    if f.file_name().to_string_lossy().ends_with(".part") {
                        out.push(f.path());
                    }
                }
            }
        }
        for root in [self.st.base_data_dir().join("builds"), self.st.base_cache_dir().join("builds")] {
            if let Ok(entries) = std::fs::read_dir(&root) {
                for e in entries.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if e.path().is_dir() && !known.contains(name.as_str()) {
                        out.push(e.path());
                    }
                }
            }
        }
        out
    }

    pub fn start_game(&mut self) {
        if self.game.is_some() {
            return;
        }
        if let Some(install) = self.st.library.active_install() {
            self.st.prepare_build_cache(install);
        }
        if let Some(install) = self.st.library.active_install().filter(|i| i.layout == Layout::Larp && i.command.trim().is_empty()).cloned()
            && !self.ensure_linux_scripts(&install.path) {
                return;
            }
        if let Some(id) = self.st.library.active.clone() {
            if self.external_games.iter().any(|(e, _)| *e == id) {
                self.report_error(
                    "This build is already running",
                    "A game of this build is running outside the launcher (started before a restart, or by hand). Stop it from Library → Builds first, so two copies do not share one prefix and save folder.",
                );
                return;
            }
            if let Some(install) = self.install_by_id(&id)
                && self.needs_setup(&self.st, &install) {
                    self.toast_tone(format!("Setting up {}'s own Proton prefix first…", install.name), 5);
                    let st = self.st.clone();
                    let script = st.setup_script();
                    self.script_task_in(&st, "Setup", script, Vec::new(), Some(AfterTask::StartAfterSetup(None)), false);
                    return;
                }
        }
        if let Some(id) = self.st.library.active.clone()
            && let Some((other, what)) = self.clash_with_running(&id) {
                self.report_error(
                    "Another build is using the same files",
                    format!("{other} is running and uses the same {what}. Stop it first, or give one of them separate storage (Library → Builds → Storage)."),
                );
                return;
            }
        // A save snapshot before every launch is cheap insurance. It covers the
        // vault and, when saves are not shared, the build's own folder. A
        // failure never blocks starting the game.
        if self.st.prefs.save_auto_backup
            && saves::backup(&self.st, "before-launch").is_ok() {
                self.refresh_saves(true);
            }
        if let Some(install) = self
            .st
            .library
            .active_install()
            .cloned()
            .filter(|i| i.layout != Layout::Larp || !i.command.trim().is_empty())
        {
            if let Err(err) = launch::ensure_build_prereqs(&install) {
                self.report_error("Could not prepare this build", err);
                return;
            }
        }
        let generic = self
            .st
            .library
            .active_install()
            .filter(|i| i.layout != Layout::Larp || !i.command.trim().is_empty())
            .cloned();
        let planned = match &generic {
            Some(install) => launch::plan_generic(&self.st, &self.env, install),
            None => launch::plan(&self.st, &self.env),
        };
        let wrapper = self.st.library.active_install().map(|i| i.wrapper.clone()).unwrap_or_default();
        let planned = planned.map(|p| launch::apply_wrapper(p, &wrapper));
        let active_id = self.st.library.active.clone().unwrap_or_default();
        let pre = self.st.library.active_install().map(|i| i.pre_launch.clone()).unwrap_or_default();
        let post = self.st.library.active_install().map(|i| i.post_launch.clone()).unwrap_or_default();
        if !pre.trim().is_empty() && !self.run_hook_script(&active_id, &pre) {
            return;
        }
        match planned {
            Ok(plan) => {
                self.last_launch = Some(plan.command_preview());
                match GameSession::start(plan, self.waker.clone()) {
                    Ok(mut session) => {
                        session.post = post.clone();
                        self.game_log.clear();
                        self.game = Some(session);
                        self.st.prefs.show_log = true;
                        self.st.save_prefs();
                        if self.st.prefs.minimize_to_tray && self.tray.is_some() {
                            self.hide_window();
                        }
                        let n = self.st.prefs.overrides.len();
                        self.toast_tone(
                            if n > 0 {
                                format!("Launching with {n} launcher setting(s) on top of your files.")
                            } else {
                                "Launching. The first start after a build change rebuilds shaders.".to_string()
                            },
                            5,
                        );
                    }
                    Err(err) => self.report_error("Could not start the game", err),
                }
            }
            Err(err) => self.report_error("Could not start the game", err),
        }
    }

    /// Run a per-build pre/post shell hook; output goes into the log.
    pub fn run_hook_script(&mut self, install_id: &str, script: &str) -> bool {
        let script = script.trim();
        if script.is_empty() {
            return true;
        }
        let Some(install) = self.install_by_id(install_id) else { return true };
        let Some(st) = self.st.scoped_to(install_id) else { return true };
        let envs = launch::base_env(&st, &self.env);
        let mut cmd = if cfg!(windows) {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", script]);
            c
        } else {
            let mut c = std::process::Command::new("sh");
            c.args(["-c", script]);
            c
        };
        cmd.current_dir(&install.path);
        for (k, v) in &envs {
            cmd.env(k, v);
        }
        cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        self.game_log.push(format!("[hook] {script}"));
        match cmd.output() {
            Ok(out) => {
                let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
                for line in text.lines().filter(|l| !l.trim().is_empty()).take(40) {
                    self.game_log.push(format!("[hook] {line}"));
                }
                if !out.status.success() {
                    self.toast_tone(format!("Hook failed ({}): {script}", out.status), 2);
                    return false;
                }
                true
            }
            Err(e) => {
                self.game_log.push(format!("[hook] {e}"));
                self.toast_tone(format!("Hook could not run: {e}"), 2);
                false
            }
        }
    }

    pub fn stop_game(&mut self) {
        if let Some(game) = &mut self.game {
            game.stopped_by_user = true;
            game.runner.stop();
            let group = game.runner.group();
            self.kill_queue.push((group, std::time::Instant::now()));
        }
    }

    fn script_task(&mut self, title: &str, script: PathBuf, args: Vec<String>, after: Option<AfterTask>, raw: bool) {
        let st = self.st.clone();
        self.script_task_in(&st, title, script, args, after, raw);
    }

    /// Run a build's script with the environment of `st` (which may be
    /// scoped to a build other than the active one).
    fn script_task_in(&mut self, st: &state::State, title: &str, script: PathBuf, args: Vec<String>, after: Option<AfterTask>, raw: bool) {
        if !script.exists() {
            self.report_error(format!("{title}: script missing"), format!("{} was not found.", script.display()));
            return;
        }
        let envs = launch::base_env(st, &self.env);
        let dir = st.root.clone();
        let label = script.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let task = Task::spawn(title.to_string(), move |tx| {
            let _ = tx.send(TaskMsg::Progress(0.02, "Running".into()));
            let mut command = std::process::Command::new("bash");
            command.arg(&script).args(&args).current_dir(&dir);
            for (key, value) in &envs {
                command.env(key, value);
            }
            command.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
            match command.output() {
                Ok(output) => {
                    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
                    if !raw {
                        text.push_str(&String::from_utf8_lossy(&output.stderr));
                    }
                    for line in text.lines() {
                        let _ = tx.send(TaskMsg::Log(if raw { line.to_string() } else { procs::strip_ansi(line) }));
                    }
                    let _ = tx.send(TaskMsg::Progress(1.0, "Finished".into()));
                    let _ = tx.send(TaskMsg::Done(if output.status.success() {
                        Ok(format!("{label} finished."))
                    } else if raw {
                        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
                    } else {
                        Err(format!("{label} reported an error; see the log."))
                    }));
                }
                Err(err) => {
                    let _ = tx.send(TaskMsg::Done(Err(format!("could not start {label}: {err}"))));
                }
            }
        });
        self.spawn_task(task, after);
    }

    /// Prepare the Proton prefix and the native DLLs (Linux setup.sh).
    pub fn run_setup(&mut self) {
        let script = self.st.setup_script();
        self.script_task("Setup", script, Vec::new(), Some(AfterTask::Components), false);
    }

    /// Ask run.sh for the exact environment it will use, profile included.
    pub fn resolve_environment(&mut self) {
        let script = self.st.run_script();
        self.script_task("Environment", script, vec!["--print-env".into()], Some(AfterTask::Environment), true);
    }

    pub fn run_larp_task(&mut self, title: &str, args: Vec<String>) {
        let plan = match launch::plan_larp_command(&self.st, &self.env, &args) {
            Ok(plan) => plan,
            Err(err) => return self.report_error(format!("{title} could not start"), err),
        };
        let task = Task::spawn(title.to_string(), move |tx| {
            let _ = tx.send(TaskMsg::Progress(0.05, "Starting".into()));
            let mut command = std::process::Command::new(&plan.program);
            command.args(&plan.args);
            for (key, value) in &plan.envs {
                command.env(key, value);
            }
            if let Some(dir) = &plan.dir {
                command.current_dir(dir);
            }
            command.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
            match command.output() {
                Ok(output) => {
                    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
                    text.push_str(&String::from_utf8_lossy(&output.stderr));
                    for line in text.lines() {
                        let _ = tx.send(TaskMsg::Log(procs::strip_ansi(line)));
                    }
                    let _ = tx.send(TaskMsg::Progress(1.0, "Finished".into()));
                    let _ = tx.send(TaskMsg::Done(if output.status.success() {
                        Ok("Done.".into())
                    } else {
                        Err(format!("exited with {:?}", output.status.code()))
                    }));
                }
                Err(err) => {
                    let _ = tx.send(TaskMsg::Done(Err(format!("could not start: {err}"))));
                }
            }
        });
        self.spawn_task(task, None);
    }

    /// Shader work runs larp.exe with the chosen number of workers.
    pub fn run_shader_task(&mut self, kind: &str) {
        let jobs = self.shader_jobs.max(1).to_string();
        let game = self.st.game_exe().map(|p| p.parent().map(Path::to_path_buf).unwrap_or(p)).unwrap_or_default();
        let game = game.display().to_string();
        let (title, args): (&str, Vec<String>) = match kind {
            "translate" => ("Verify shader translation", vec!["shaders".into(), "translate".into(), game, "--jobs".into(), jobs]),
            "validate" => (
                "Verify + DXIL validation",
                vec!["shaders".into(), "translate".into(), game, "--validate".into(), "--jobs".into(), jobs],
            ),
            "pipelines" => ("Build host pipelines", vec!["shaders".into(), "pipelines".into(), game, "--jobs".into(), jobs]),
            _ => ("Config check", vec!["config".into()]),
        };
        self.run_larp_task(title, args);
    }

    // ------------------------------------------------------------------
    // Presets and Smart Tune: launcher profile first, files only when needed
    // ------------------------------------------------------------------

    /// Values a preset or a recommendation changes. Env-capable values go to
    /// the launcher profile; the rest must be written to settings.ini.
    /// Returns (profile changes, settings.ini changes with their keys).
    fn apply_values(&mut self, values: &[(String, Option<String>, bool)]) -> (usize, Vec<String>) {
        let mut profile = 0;
        let mut written = Vec::new();
        for (key, value, is_setting) in values {
            let var = if *is_setting {
                self.catalog
                    .get(key)
                    .and_then(|o| o.env_var())
                    .filter(|v| !super::options::FILE_ONLY_VARS.contains(&v.as_str()))
            } else {
                Some(key.clone())
            };
            match var {
                Some(var) => {
                    if !self.caps.supports(&var) {
                        continue;
                    }
                    let ini = self.ini_key_for(&var);
                    let current = self.st.prefs.overrides.get(&var).cloned();
                    if current.as_deref() != value.as_deref() {
                        self.set_profile(&var, value.as_deref().unwrap_or(""), ini.as_deref());
                        profile += 1;
                    }
                }
                None => {
                    if self.catalog.get(key).is_none() {
                        continue;
                    }
                    let v = value.clone().unwrap_or_else(|| "default".into());
                    if self.catalog.get(key).map(|o| o.value != v).unwrap_or(false) && self.write_setting(key, &v) {
                        written.push(key.clone());
                    }
                }
            }
        }
        (profile, written)
    }

    fn summarize(&mut self, what: &str, profile: usize, written: &[String]) {
        if written.is_empty() {
            self.toast_tone(format!("{what}: {profile} value(s) set in the launcher profile; your files are unchanged."), 1);
        } else {
            self.toast_tone(
                format!(
                    "{what}: {profile} value(s) in the launcher profile. Modified settings.ini for {} (cannot be passed at launch).",
                    written.join(", ")
                ),
                2,
            );
        }
    }

    /// The settings.ini keys a preset has to write because no variable carries them.
    pub fn preset_file_keys(&self, id: &str) -> Vec<String> {
        let Some(preset) = presets::find(id) else { return Vec::new() };
        preset
            .settings
            .iter()
            .filter(|(k, _)| self.catalog.get(k).is_some())
            .filter(|(k, _)| {
                self.catalog
                    .get(k)
                    .and_then(|o| o.env_var())
                    .filter(|v| !super::options::FILE_ONLY_VARS.contains(&v.as_str()))
                    .is_none()
            })
            .map(|(k, _)| k.to_string())
            .collect()
    }

    pub fn apply_preset(&mut self, id: &str) {
        let Some(preset) = presets::find(id) else {
            self.toast("Unknown preset.");
            return;
        };
        let mut values: Vec<(String, Option<String>, bool)> =
            preset.settings.iter().map(|(k, v)| (k.to_string(), Some(v.to_string()), true)).collect();
        values.extend(preset.env.iter().map(|(k, v)| (k.to_string(), Some(v.to_string()), false)));
        let (profile, written) = self.apply_values(&values);
        self.summarize(&format!("Applied “{}”", preset.name), profile, &written);
    }

    pub fn smart_plan(&self) -> smart::Plan {
        let has = |k: &str| self.catalog.get(k).is_some();
        let resolutions = self.catalog.get("resolution").map(|o| o.values.clone()).unwrap_or_default();
        let dlss = self.component("dlss");
        // Fitting is closed form on a few hundred sessions at most: cheaper
        // than caching it.
        let score = smart::render_gpu(&self.hw, &self.st.prefs.render_gpu).map(|g| g.score).unwrap_or(40.0) as f64;
        let learned = crate::core::learn::Learned::from_sessions(&self.st.prefs.sessions, score, util::now_secs());
        let build_id = self.st.library.active.clone();
        smart::plan(&smart::Inputs {
            hw: &self.hw,
            os: self.st.os,
            goal: self.smart_goal,
            pinned_gpu: &self.st.prefs.render_gpu,
            has_dlss: dlss.map(|s| s.present).unwrap_or(false),
            has_dlssg: dlss.map(|s| s.files.iter().any(|(f, _)| f == "nvngx_dlssg.dll")).unwrap_or(false),
            has_fsr: self.has_component("fsr") || self.comp_status.is_empty(),
            has_ditto: self.has_component("dittosr"),
            resolutions,
            has_setting: &has,
            learned: learned.as_ref(),
            build_id: build_id.as_deref(),
        })
    }

    /// What a recommendation's target resolves to now.
    pub fn rec_current(&self, rec: &smart::Rec) -> Option<String> {
        match rec.target {
            smart::Target::Env => self.effective(&rec.key),
            smart::Target::Setting => self.effective_ini(&rec.key).filter(|v| v != "default"),
        }
    }

    /// Does applying this recommendation have to write a file?
    pub fn rec_writes_file(&self, rec: &smart::Rec) -> bool {
        rec.target == smart::Target::Setting
            && self
                .catalog
                .get(&rec.key)
                .and_then(|o| o.env_var())
                .filter(|v| !super::options::FILE_ONLY_VARS.contains(&v.as_str()))
                .is_none()
    }

    pub fn apply_recs(&mut self, recs: &[smart::Rec], what: &str) {
        let values: Vec<(String, Option<String>, bool)> = recs
            .iter()
            .filter(|r| self.rec_current(r) != r.value)
            .map(|r| (r.key.clone(), r.value.clone(), r.target == smart::Target::Setting))
            .collect();
        let (profile, written) = self.apply_values(&values);
        self.summarize(what, profile, &written);
    }

    /// Put settings.ini back to the layer defaults (explicitly asked for).
    pub fn reset_settings(&mut self) {
        for opt in &mut self.catalog.options {
            opt.value = "default".to_string();
            if let Some(line) = self.catalog.raw.get_mut(opt.line) {
                *line = format!("{} = default", opt.key);
            }
        }
        match self.catalog.save() {
            Ok(()) => self.toast_tone("Modified settings.ini: every title option reset to default.", 2),
            Err(err) => self.toast(format!("Could not save settings.ini: {err}")),
        }
    }

    pub fn restore_settings_backup(&mut self) {
        let Some(path) = self.st.settings_ini() else { return };
        let backup = path.with_extension("ini.launcher-backup");
        if !backup.is_file() {
            self.toast_tone("No launcher backup of settings.ini exists.", 2);
            return;
        }
        match std::fs::copy(&backup, &path) {
            Ok(_) => {
                self.refresh_catalog();
                self.toast_tone("settings.ini restored from the launcher's backup.", 1);
            }
            Err(err) => self.report_error("Could not restore settings.ini", err.to_string()),
        }
    }

    // ------------------------------------------------------------------
    // Portable mode, accounts, desktop shortcut
    // ------------------------------------------------------------------

    pub fn enable_portable(&mut self, root: &str) {
        let path = util::expand_path(root);
        for sub in ["config", "data", "cache", "accounts"] {
            let _ = std::fs::create_dir_all(path.join(sub));
        }
        let target = path.join("config").join("linux.env");
        if !target.exists() && self.st.linux_env.exists() {
            let _ = std::fs::copy(&self.st.linux_env, &target);
        }
        self.st.prefs.portable = true;
        self.st.prefs.portable_root = path.display().to_string();
        self.st.linux_env = target;
        self.st.accounts_root = path.join("accounts");
        self.st.save_prefs();
        self.reload_env();
        self.toast(format!("Portable mode on: {}", path.display()));
    }

    pub fn disable_portable(&mut self) {
        self.st.prefs.portable = false;
        self.st.linux_env = self.st.config_dir.join("linux.env");
        self.st.accounts_root = crate::core::platform::default_data_dir()
            .parent()
            .map(|p| p.join("larp-accounts"))
            .unwrap_or_else(|| self.st.config_dir.join("accounts"));
        self.st.save_prefs();
        self.reload_env();
        self.toast("Portable mode off; per-user locations are used again.");
    }

    pub fn create_account(&mut self) {
        let name = self.accounts_new_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        if self.st.accounts.entries.iter().any(|a| a.name.eq_ignore_ascii_case(&name)) {
            self.toast_tone(format!("An account called {name} already exists."), 2);
            return;
        }
        if self.game.is_some() {
            self.toast_tone("Stop the game before switching accounts.", 2);
            return;
        }
        let slug = slugify(&name);
        let _ = std::fs::create_dir_all(self.st.accounts_root.join(&slug));
        self.st.accounts.entries.push(state::Account {
            name: name.clone(),
            slug: slug.clone(),
            note: self.accounts_new_note.trim().to_string(),
            created: util::now_secs(),
        });
        self.st.prefs.account = Some(slug);
        self.st.save_accounts();
        self.st.save_prefs();
        self.accounts_new_name.clear();
        self.accounts_new_note.clear();
        self.after_account_switch();
        self.toast(format!("Created {name}. It starts with default settings."));
    }

    pub fn use_account(&mut self, slug: Option<String>) {
        if self.game.is_some() {
            self.toast_tone("Stop the game before switching accounts.", 2);
            return;
        }
        if self.st.prefs.account == slug {
            return;
        }
        self.st.prefs.account = slug;
        self.st.save_prefs();
        self.after_account_switch();
        let name = self.st.active_account().map(|a| a.name.clone()).unwrap_or_else(|| "the default profile".into());
        self.toast(format!("Switched to {name}."));
    }

    fn after_account_switch(&mut self) {
        self.refresh_catalog();
        self.reload_env();
        self.refresh_components();
        self.refresh_saves(true);
        self.facts.at = None;
    }

    pub fn create_shortcut(&mut self) {
        let targets = desktop::DesktopTargets {
            desktop: true,
            menu: true,
            name: self.st.prefs.desktop_name.clone(),
            comment: self.st.prefs.desktop_comment.clone(),
            icon: Some(PathBuf::from(&self.desktop_icon)),
        };
        match desktop::create(&self.st, &targets) {
            Ok(created) => {
                self.st.prefs.icon_png = self.desktop_icon.clone();
                self.st.save_prefs();
                self.toast(format!("Created {} shortcut(s).", created.paths.len()));
            }
            Err(err) => self.report_error("Could not create the shortcut", err),
        }
    }

    // ------------------------------------------------------------------
    // Updates of the active Larp build
    // ------------------------------------------------------------------

    pub fn spawn_install(&mut self, tag: String, asset: String, url: String) {
        let cache = self.st.base_cache_dir();
        let root = self.st.root.clone();
        let sums_url = self
            .releases
            .iter()
            .find(|r| r.tag_name == tag)
            .and_then(builds::sums_asset)
            .map(|a| a.browser_download_url.clone());
        let keep = self.st.prefs.keep_downloads;
        let task = Task::spawn_cancellable(format!("Install {tag}"), move |tx, cancel| {
            install_worker(tx, cancel, tag, asset, url, sums_url, cache, root, keep);
        });
        self.spawn_task(task, Some(AfterTask::Installed));
    }

    pub fn channel_ok(&self, r: &builds::Release) -> bool {
        match self.st.prefs.channel {
            state::Channel::Stable => !r.prerelease,
            state::Channel::Test => r.prerelease,
            state::Channel::All => true,
        }
    }

    pub fn source_channel_ok(&self, source_id: &str, r: &builds::Release) -> bool {
        match self.st.library.source(source_id).map(|s| s.channel_or_all()).unwrap_or("all") {
            "stable" => !r.prerelease,
            "test" => r.prerelease,
            _ => true,
        }
    }

    /// Best package of a release for this PC: the closest platform (Linux
    /// preferred on Linux, Windows usable through Proton), then GPU flavour,
    /// then UPDATE over a FULL of the same version line.
    pub fn best_asset<'a>(&self, release: &'a builds::Release, installed: Option<&str>) -> Option<&'a builds::Asset> {
        let os = Os::detect();
        let vendor = self.hw.vendor().to_string();
        let candidates: Vec<&builds::Asset> = release
            .assets
            .iter()
            .filter(|a| a.is_package() && !(os == Os::Windows && a.os() == builds::BuildOs::Linux))
            .collect();
        if candidates.is_empty() {
            // Installer-only releases (NSIS/MSI/Inno Setup): the unpackers
            // turn them into the program files without running them.
            if crate::core::components::has_installer_extractor() {
                return release.assets.iter().filter(|a| a.kind() == Kind::Installer).max_by_key(|a| a.fit(os, &vendor));
            }
            return None;
        }
        let top_fit = candidates.iter().map(|a| a.fit(os, &vendor)).max()?;
        let top: Vec<&builds::Asset> = candidates.iter().copied().filter(|a| a.fit(os, &vendor) == top_fit).collect();
        let full_installed = self.facts.build.as_ref().map(|b| b.kind.eq_ignore_ascii_case("FULL")).unwrap_or(false);
        let same_line = installed.map(|t| builds::same_core(t, &release.tag_name)).unwrap_or(false);
        let want_update = full_installed && same_line;
        let preferred = if want_update { Kind::Update } else { Kind::Full };
        top.iter()
            .copied()
            .find(|a| a.kind() == preferred)
            .or_else(|| top.iter().copied().find(|a| matches!(a.kind(), Kind::Full | Kind::Package)))
            .or_else(|| top.first().copied())
    }

    /// (tag, asset, url, size) of a newer build for this PC, if one is published.
    pub fn update_offer(&self) -> Option<(String, String, String, u64)> {
        let installed = self.facts.build.as_ref().map(|b| b.tag.clone()).filter(|t| !t.is_empty())?;
        let newest = self
            .releases
            .iter()
            .filter(|r| self.channel_ok(r) || r.tag_name == installed)
            .filter(|r| builds::version_order(&r.tag_name) > builds::version_order(&installed))
            .filter(|r| self.best_asset(r, Some(&installed)).is_some())
            .max_by(|a, b| builds::version_order(&a.tag_name).cmp(&builds::version_order(&b.tag_name)))?;
        let asset = self.best_asset(newest, Some(&installed))?;
        Some((newest.tag_name.clone(), asset.name.clone(), asset.browser_download_url.clone(), asset.size))
    }

    /// The FULL package of the installed tag, for a repair.
    pub fn repair_offer(&self) -> Option<(String, String, String, u64)> {
        let installed = self.facts.build.as_ref().map(|b| b.tag.clone())?;
        let release = self.releases.iter().find(|r| r.tag_name == installed)?;
        let os = Os::detect();
        let vendor = self.hw.vendor().to_string();
        let candidates: Vec<&builds::Asset> = release.assets.iter().filter(|a| a.is_package()).collect();
        let asset = candidates
            .iter()
            .copied()
            .filter(|a| matches!(a.kind(), Kind::Full | Kind::Package))
            .max_by_key(|a| a.fit(os, &vendor))
            .or_else(|| candidates.iter().copied().max_by_key(|a| a.fit(os, &vendor)))?;
        Some((release.tag_name.clone(), asset.name.clone(), asset.browser_download_url.clone(), asset.size))
    }

    pub fn check_updates(&mut self) {
        if self.releases_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(builds::fetch_releases());
            waker();
        });
        self.releases_rx = Some(rx);
        self.updates_error = None;
    }

    /// Ask before installing a release package.
    pub fn offer_install(&mut self, tag: String, asset: String, url: String, size: u64) {
        let message = format!(
            "Download {asset} ({}) and install it over {}?\n\nA rollback archive of the files it replaces is kept. settings.ini, linux.env and your saves are not touched.",
            util::human_bytes(size),
            self.st.root.display()
        );
        self.ask(format!("Install {tag}"), message, "Install", ConfirmAction::InstallRelease { tag, asset, url });
    }

    // ------------------------------------------------------------------
    // PortWatch
    // ------------------------------------------------------------------

    /// Start a background fetch. The poll keeps the last good copy on errors.
    pub fn refresh_portwatch(&mut self) {
        if self.portwatch_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(portwatch::fetch());
            waker();
        });
        self.portwatch_rx = Some(rx);
        self.portwatch_error = None;
    }

    pub fn poll_portwatch(&mut self) {
        if let Some(rx) = &self.portwatch_rx {
            match rx.try_recv() {
                Ok(Ok(feed)) => {
                    let interval = self.st.prefs.portwatch_interval_min.clamp(5, 1_440) * 60;
                    self.st.prefs.portwatch_last = feed.fetched_at;
                    self.st.save_prefs();
                    portwatch::save_cache(&self.st.config_dir, &feed);
                    self.portwatch_next = feed.fetched_at + interval;
                    self.portwatch = feed;
                    self.portwatch_error = None;
                    self.portwatch_rx = None;
                }
                Ok(Err(err)) => {
                    self.portwatch_error = Some(err);
                    self.portwatch_cooldown = util::now_secs() + 120;
                    self.portwatch_next = self.portwatch_cooldown;
                    self.portwatch_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.portwatch_error = Some("the PortWatch update stopped unexpectedly".into());
                    self.portwatch_cooldown = util::now_secs() + 120;
                    self.portwatch_rx = None;
                }
                Err(_) => {}
            }
        }
        let now = util::now_secs();
        if self.st.prefs.portwatch_auto && !self.gaming() && self.portwatch_rx.is_none() && now >= self.portwatch_next && now >= self.portwatch_cooldown {
            self.refresh_portwatch();
        }
    }

    /// Projects after the search, GPU, tier and sort choices.
    pub fn portwatch_listing(&self) -> Vec<portwatch::CatalogEntry> {
        let query = self.portwatch_query.trim().to_lowercase();
        let gpu = self.portwatch_gpu.clone();
        let tier = self.portwatch_tier.clone();
        let mut entries: Vec<portwatch::CatalogEntry> = self
            .portwatch
            .entries
            .iter()
            .filter(|e| e.available || self.show_unavailable)
            .filter(|e| {
                query.is_empty()
                    || e.effort.name.to_lowercase().contains(&query)
                    || e.effort.repo.as_deref().unwrap_or("").to_lowercase().contains(&query)
                    || e.effort.summary.as_deref().unwrap_or("").to_lowercase().contains(&query)
                    || e.effort.approach.as_deref().unwrap_or("").to_lowercase().contains(&query)
            })
            .filter(|e| {
                gpu == "all"
                    || gpu == "any"
                    || e.effort.gpu.as_ref().is_some_and(|g| g.iter().any(|v| v.eq_ignore_ascii_case(&gpu)))
                    || e.lab.as_ref().is_some_and(|l| l.by_vendor.keys().any(|v| v.eq_ignore_ascii_case(&gpu)))
            })
            .filter(|e| tier == "all" || e.effort.tier.eq_ignore_ascii_case(&tier))
            .cloned()
            .collect();
        match self.portwatch_sort.as_str() {
            "lab" => entries.sort_by(|a, b| {
                let sa = a.lab.as_ref().and_then(|l| l.lab.as_ref()).map(|l| l.score).unwrap_or(0.0);
                let sb = b.lab.as_ref().and_then(|l| l.lab.as_ref()).map(|l| l.score).unwrap_or(0.0);
                sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
            }),
            "fps" => entries.sort_by(|a, b| {
                let fa = a.effort.gta.as_ref().map(|g| g.fps).unwrap_or(0.0);
                let fb = b.effort.gta.as_ref().map(|g| g.fps).unwrap_or(0.0);
                fb.partial_cmp(&fa).unwrap_or(std::cmp::Ordering::Equal)
            }),
            "stars" => entries.sort_by_key(|e| std::cmp::Reverse(e.effort.stats.as_ref().map(|s| s.stars).unwrap_or(0))),
            "activity" => entries.sort_by_key(|e| std::cmp::Reverse(e.effort.stats.as_ref().map(|s| s.commits_7d).unwrap_or(0))),
            _ => entries.sort_by_key(|e| e.rank),
        }
        entries
    }

    /// Add a GitHub repository as a library source (and clone it, if asked).
    pub fn add_repo_source(&mut self, repo: &str, name: &str, note: &str, branch: Option<String>, clone: bool) {
        if repo.trim().is_empty() {
            self.toast_tone("This project has no public repository.", 2);
            return;
        }
        if let Some(existing) = self.st.library.sources.iter().find(|s| s.repo.eq_ignore_ascii_case(repo)) {
            let id = existing.id.clone();
            self.fallback_used.remove(&id);
            self.selected_source = Some(id.clone());
            if clone {
                self.clone_and_build_source(&id, true);
            } else {
                self.toast_tone(format!("{name} is already one of your sources."), 2);
            }
            return;
        }
        match self.st.library.add_source(repo, name, Origin::PortWatch, note) {
            Ok(id) => {
                if let Some(branch) = branch
                    && let Some(source) = self.st.library.sources.iter_mut().find(|s| s.id == id) {
                        source.branch = branch;
                    }
                self.st.save_library();
                self.fallback_used.remove(&id);
                self.selected_source = Some(id.clone());
                if clone {
                    self.clone_and_build_source(&id, true);
                } else {
                    self.toast(format!("{name} added to your sources (Library → Builds)."));
                }
            }
            Err(err) => self.toast(err),
        }
    }

    /// Clone a source and build it once the clone lands, activating it if the
    /// build leaves something runnable. If it is already cloned, build or
    /// activate that checkout right away.
    pub fn clone_and_build_source(&mut self, source_id: &str, activate: bool) {
        if !library::git_available() {
            self.report_error(
                "git is not installed",
                format!("Install git first: {}", crate::core::toolkit::tool_hint("git")),
            );
            return;
        }
        let id = format!("{source_id}-git");
        if !self.source_releases.contains_key(source_id) && !self.source_rx.iter().any(|(s, _)| s == source_id) {
            self.fetch_source(source_id);
        }
        if let Some(existing) = self.install_by_id(&id).filter(|i| i.path.exists()) {
            if existing.layout.runnable() {
                if activate {
                    self.activate_install(&id);
                } else {
                    self.toast(format!("{} is already cloned and ready.", existing.name));
                }
            } else if build_method(&existing).is_some() {
                if activate {
                    self.activate_next = Some(id.clone());
                }
                self.build_install(&id);
            } else {
                self.toast_tone(format!("{} is cloned but has no recognised build script.", existing.name), 2);
            }
            return;
        }
        self.pending_builds.insert(id.clone());
        if activate {
            self.activate_next = Some(id);
        }
        self.clone_source(source_id);
    }

    pub fn add_portwatch_project(&mut self, project: &str, clone: bool) {
        let Some(entry) = self.portwatch.entries.iter().find(|e| e.effort.name == project).cloned() else { return };
        let e = &entry.effort;
        self.add_repo_source(e.repo.as_deref().unwrap_or(""), &e.name, e.summary.as_deref().unwrap_or(""), e.branch.clone(), clone);
    }

    /// PortWatch "Install": add the project as a source, fetch its releases
    /// and install the newest one that has a package for this PC, then make
    /// it the active build. A project without packages is cloned instead.
    pub fn install_portwatch_project(&mut self, project: &str) {
        let Some(entry) = self.portwatch.entries.iter().find(|e| e.effort.name == project).cloned() else { return };
        let e = &entry.effort;
        self.install_project_source(e.repo.clone().unwrap_or_default(), &e.name, e.summary.as_deref().unwrap_or(""), e.branch.clone());
    }

    /// Install the newest release package of a repository, or clone it to
    /// build from source when it publishes no package for this PC.
    pub fn install_project_source(&mut self, repo: String, name: &str, summary: &str, branch: Option<String>) {
        if repo.trim().is_empty() {
            self.toast_tone("This project has no public repository.", 2);
            return;
        }
        if self.task_running() {
            self.toast_tone("Another task is still running; wait for it or cancel it in the status bar.", 2);
            return;
        }
        let id = match self.st.library.sources.iter().find(|s| s.repo.eq_ignore_ascii_case(&repo)) {
            Some(s) => s.id.clone(),
            None => match self.st.library.add_source(&repo, name, Origin::PortWatch, summary) {
                Ok(id) => {
                    if let Some(branch) = branch
                        && let Some(source) = self.st.library.sources.iter_mut().find(|s| s.id == id) {
                            source.branch = branch;
                        }
                    self.st.save_library();
                    id
                }
                Err(err) => {
                    self.toast(err);
                    return;
                }
            },
        };
        self.selected_source = Some(id.clone());
        self.fallback_used.remove(&id);
        self.pending_installs.insert(id.clone());
        self.source_releases.remove(&id);
        self.fetch_source(&id);
        self.toast_tone(format!("Looking for {name}'s newest release…"), 5);
    }

    /// Install and clone actions for a PortWatch Lab row, passed as `repo|name`.
    pub fn install_portwatch_repo(&mut self, arg: &str) {
        let (repo, name) = arg.split_once('|').unwrap_or((arg, arg));
        self.install_project_source(repo.to_string(), name, "", None);
    }

    pub fn source_portwatch_repo(&mut self, arg: &str, clone: bool) {
        let (repo, name) = arg.split_once('|').unwrap_or((arg, arg));
        self.add_repo_source(repo, name, "", None, clone);
    }

    /// Install the newest release of a source that has a package for this PC.
    pub fn install_latest(&mut self, source_id: &str) {
        let activate = self.updating.remove(source_id).unwrap_or(true);
        self.install_latest_as(source_id, activate);
    }

    fn install_latest_as(&mut self, source_id: &str, activate: bool) {
        let Some(source) = self.st.library.source(source_id).cloned() else { return };
        let releases = match self.source_releases.get(source_id) {
            Some(Ok(r)) => r.clone(),
            Some(Err(err)) => {
                if library::git_available() {
                    self.toast_tone(
                        format!("Could not read {}'s releases ({err}); cloning the source to build it instead.", source.name),
                        2,
                    );
                    self.clone_and_build_source(source_id, activate);
                } else {
                    self.report_error(format!("Could not read {}'s releases", source.name), err.clone());
                }
                return;
            }
            None => return,
        };
        let pick = releases
            .iter()
            .filter(|r| !r.draft && self.source_channel_ok(source_id, r))
            .find_map(|r| self.best_asset(r, None).map(|a| (r.tag_name.clone(), a.name.clone())));
        match pick {
            Some((tag, asset)) => {
                let id = format!("{}-{}", source.id, library::slug(&tag));
                if let Some(existing) = self.install_by_id(&id).filter(|i| i.path.exists()) {
                    if activate {
                        self.activate_install(&existing.id);
                        self.toast(format!("{} {tag} is already installed; it is now the active build.", source.name));
                    } else {
                        self.toast(format!("{} {tag} is already installed.", source.name));
                    }
                    return;
                }
                if activate {
                    self.activate_next = Some(id);
                }
                self.install_release_to_library(source_id, &tag, &asset);
            }
            None if library::git_available() && !self.fallback_used.contains(source_id) => {
                self.toast_tone(format!("{} has no downloadable package for this PC; cloning the source to build it.", source.name), 2);
                self.clone_and_build_source(source_id, activate);
            }
            None if self.fallback_used.contains(source_id) => self.report_error(
                format!("{} has no runnable package", source.name),
                "Its releases have no package for this PC and the source build did not produce a runnable program. Check the Toolkit → Source build prerequisites, or install the build on a supported platform.",
            ),
            None => self.report_error(
                format!("{} has no package for this PC", source.name),
                "None of its releases has a package for this system, and git is not installed to build it from source.",
            ),
        }
    }

    /// Folders a build deletion must never touch: saves, the vault, backups,
    /// the launcher's own config and data, and the portable folder.
    pub fn protected_paths(&self) -> Vec<PathBuf> {
        let mut out = vec![
            saves::vault_dir(&self.st),
            saves::backups_dir(&self.st),
            self.st.config_dir.clone(),
            self.st.data_dir(),
        ];
        if self.st.prefs.portable {
            out.push(util::expand_path(&self.st.prefs.portable_root));
        }
        // The game itself (the folder of game_scarlett_master.exe).
        if let Some(dir) = self.st.game_exe().and_then(|g| g.parent().map(Path::to_path_buf)) {
            out.push(dir);
        }
        out.push(self.st.base_data_dir());
        out.push(saves::backups_dir(&self.st).parent().map(Path::to_path_buf).unwrap_or_default());
        for loc in saves::discover(&self.st) {
            out.push(loc.saves.clone());
            if let Some(s) = loc.storage {
                out.push(s);
            }
        }
        out.into_iter().filter_map(|p| std::fs::canonicalize(&p).ok()).collect()
    }

    /// What deleting a build keeps, for the confirmation.
    pub fn delete_keeps(&self) -> String {
        let data = crate::core::procs::home_relative(&self.st.data_dir());
        format!(
            "Kept: your saves and settings.ini ({data}), the save vault and its backups, linux.env and the launcher profile. Only the build folder is removed.",
        )
    }

    // ------------------------------------------------------------------
    // Library
    // ------------------------------------------------------------------

    /// Remove the desktop / menu entries made for a build folder that is being
    /// deleted or forgotten. Returns a sentence for the toast ("" when none).
    pub fn remove_build_shortcuts(&mut self, root: &std::path::Path) -> String {
        let paths = desktop::entries_for_build(&self.st, root);
        if paths.is_empty() {
            return String::new();
        }
        let removed = desktop::remove(&paths).iter().filter(|m| m.starts_with("removed ")).count();
        format!(" Its {removed} desktop/menu shortcut(s) were removed.")
    }

    /// Remove launcher shortcuts whose build folder no longer exists (the
    /// build was deleted outside the launcher). They cannot start anything.
    pub fn remove_stale_shortcuts(&mut self) {
        let paths = desktop::stale_entries(&self.st);
        if paths.is_empty() {
            return;
        }
        let removed = desktop::remove(&paths).iter().filter(|m| m.starts_with("removed ")).count();
        if removed > 0 {
            self.toast_tone(format!("Removed {removed} shortcut(s) to a build folder that no longer exists."), 5);
        }
    }

    /// Drop library entries whose folder was deleted outside the launcher.
    pub fn prune_library(&mut self) {
        let before = self.st.library.installs.len();
        let active = self.st.library.active.clone();
        self.st.library.installs.retain(|i| i.path.exists() || Some(&i.id) == active.as_ref());
        if self.st.library.installs.len() != before {
            self.st.save_library();
        }
    }

    pub fn fetch_source(&mut self, id: &str) {
        let Some(source) = self.st.library.source(id).cloned() else { return };
        if self.source_rx.iter().any(|(s, _)| s == id) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(builds::fetch_releases_for(&source.repo));
            waker();
        });
        self.source_rx.push((id.to_string(), rx));
    }

    pub fn install_release_to_library(&mut self, source_id: &str, tag: &str, asset_name: &str) {
        let Some(source) = self.st.library.source(source_id).cloned() else { return };
        let Some(Ok(releases)) = self.source_releases.get(source_id) else { return };
        let Some(release) = releases.iter().find(|r| r.tag_name == tag).cloned() else { return };
        let Some(asset) = release.assets.iter().find(|a| a.name == asset_name).cloned() else { return };
        let lib = self.st.library_dir();
        let dest = lib.join(&source.id).join(library::slug(&release.tag_name));
        let archive = lib.join(".downloads").join(&asset.name);
        let url = asset.browser_download_url.clone();
        let sums_url = builds::sums_asset(&release).map(|a| a.browser_download_url.clone());
        let digest = asset
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(|d| d.to_ascii_lowercase());
        let sha_asset_url = release
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(&format!("{asset_name}.sha256")))
            .map(|a| a.browser_download_url.clone());
        let asset_name = asset.name.clone();
        let keep = self.st.prefs.keep_downloads;
        // The archive plus its unpacked files.
        if let Err(e) = crate::core::disk::check(&lib, asset.size.saturating_mul(3), &asset.name) {
            self.report_error("Not enough disk space", e);
            return;
        }
        let base_id = format!("{}-{}", source.id, library::slug(&release.tag_name));
        // A second package of the same release (another platform or file)
        // installs beside the first instead of overwriting it.
        let collision = self.st.library.installs.iter().any(|i| i.id == base_id && !matches!(&i.kind, InstallKind::Release { asset: existing, .. } if existing == &asset.name));
        let id = if collision {
            format!("{}-{}", base_id, library::slug(&asset.name))
        } else {
            base_id
        };
        let dest = if collision { lib.join(&source.id).join(library::slug(&id)) } else { dest };
        let install = Install {
            id,
            source: source.id.clone(),
            name: format!("{} {} ({})", source.name, release.tag_name, asset.name),
            kind: InstallKind::Release { tag: release.tag_name.clone(), asset: asset.name.clone() },
            path: dest.clone(),
            layout: Layout::Unknown,
            added: util::now_secs(),
            command: String::new(),
            env: String::new(),
            version: release.tag_name.clone(),
            isolation: Default::default(),
            profile: None,
            proton: String::new(),
            wrapper: String::new(),
            pre_launch: String::new(),
            post_launch: String::new(),
        };
        let task = Task::spawn_cancellable(format!("Library install {}", release.tag_name), move |tx, cancel| {
            let _ = tx.send(TaskMsg::Log(format!("Downloading {asset_name}")));
            if let Err(e) = builds::download_cancellable(&url, &archive, Some(&cancel), |p| {
                let _ = tx.send(TaskMsg::Progress(p.fraction * 0.85, p.stage.clone()));
            }) {
                let _ = tx.send(TaskMsg::Done(Err(e)));
                return;
            }
            let mut expected = digest;
            if expected.is_none()
                && let Some(sums) = sums_url {
                    let sums_path = archive.with_extension("sha256sums");
                    if builds::download(&sums, &sums_path, |_| {}).is_ok() {
                        let text = util::read_text(&sums_path).unwrap_or_default();
                        let _ = std::fs::remove_file(&sums_path);
                        expected = builds::parse_sums(&text).into_iter().find(|(n, _)| *n == asset_name).map(|(_, h)| h);
                    }
                }
            if expected.is_none()
                && let Some(sha_url) = sha_asset_url {
                    let sha_path = archive.with_extension("asset.sha256");
                    if builds::download(&sha_url, &sha_path, |_| {}).is_ok() {
                        let text = util::read_text(&sha_path).unwrap_or_default();
                        let _ = std::fs::remove_file(&sha_path);
                        expected = text.split_whitespace().next().map(|h| h.to_ascii_lowercase());
                    }
                }
            match expected {
                Some(expected) => {
                    let actual = util::sha256_file(&archive).unwrap_or_default();
                    if actual != expected {
                        let _ = std::fs::remove_file(&archive);
                        let _ = tx.send(TaskMsg::Done(Err(format!("checksum mismatch for {asset_name}"))));
                        return;
                    }
                    let _ = tx.send(TaskMsg::Log("SHA-256 verified.".into()));
                }
                None => {
                    let _ = tx.send(TaskMsg::Log("No checksum listed for this asset; installing unverified.".into()));
                }
            }
            let _ = tx.send(TaskMsg::Progress(0.9, "Extracting".into()));
            match library::install_package(&archive, &dest) {
                Ok(layout) => {
                    if !keep {
                        let _ = std::fs::remove_file(&archive);
                    }
                    let _ = tx.send(TaskMsg::Log(format!("Installed to {} ({})", dest.display(), layout.label())));
                    let _ = tx.send(TaskMsg::Progress(1.0, "Done".into()));
                    let _ = tx.send(TaskMsg::Done(Ok(format!("{asset_name} installed to the library."))));
                }
                Err(e) => {
                    let _ = tx.send(TaskMsg::Done(Err(e)));
                }
            }
        });
        self.spawn_task(task, Some(AfterTask::RegisterInstall(install)));
    }

    pub fn clone_source(&mut self, source_id: &str) {
        if !library::git_available() {
            self.report_error(
                "git is not installed",
                format!("Install git first: {}", crate::core::toolkit::tool_hint("git")),
            );
            return;
        }
        let Some(source) = self.st.library.source(source_id).cloned() else { return };
        let dest = self.st.library_dir().join(&source.id).join("source");
        let id = format!("{}-git", source.id);
        if self.st.library.installs.iter().any(|i| i.id == id) && dest.exists() {
            self.toast_tone("Already cloned: use “Pull updates” on it.", 2);
            return;
        }
        let shallow = self.st.prefs.shallow_clones;
        if let Err(e) = crate::core::disk::check(&dest, 3 * 1024 * 1024 * 1024, &format!("a clone of {}", source.repo)) {
            self.report_error("Not enough disk space", e);
            return;
        }
        let branch = source.branch.clone();
        let install = Install {
            id,
            source: source.id.clone(),
            name: format!("{} (source)", source.name),
            kind: InstallKind::Clone { branch: branch.clone() },
            path: dest.clone(),
            layout: Layout::Unknown,
            added: util::now_secs(),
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
        let repo = source.repo.clone();
        let task = Task::spawn_cancellable(format!("Clone {repo}"), move |tx, cancel| {
            let result = library::clone(&repo, &branch, &dest, shallow, &tx, &cancel);
            let _ = tx.send(TaskMsg::Done(result.map(|_| format!("{repo} cloned to {}", dest.display()))));
        });
        self.spawn_task(task, Some(AfterTask::RegisterInstall(install)));
    }

    pub fn install_by_id(&self, id: &str) -> Option<Install> {
        self.st.library.installs.iter().find(|i| i.id == id).cloned()
    }

    pub fn pull_clone(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        let task = Task::spawn_cancellable(format!("Update {}", install.name), move |tx, cancel| {
            let result = library::pull(&install.path, &tx, &cancel);
            let _ = tx.send(TaskMsg::Done(result));
        });
        self.spawn_task(task, Some(AfterTask::RefreshInstall(id.to_string())));
    }

    pub fn clean_clone(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        self.sizes.invalidate();
        let task = Task::spawn_cancellable(format!("Clean {}", install.name), move |tx, cancel| {
            let result = library::clean_ignored(&install.path, &tx, &cancel);
            let _ = tx.send(TaskMsg::Done(result.map(|_| "Build files removed.".to_string())));
        });
        self.spawn_task(task, Some(AfterTask::RefreshInstall(id.to_string())));
    }

    /// When a source build cannot produce a runnable program on this PC,
    /// install the project's newest usable release package/installer instead.
    /// One automatic fallback per user action; true when a fallback started.
    pub fn try_release_fallback(&mut self, install: &Install, why: &str) -> bool {
        let source_id = install.source.clone();
        if source_id.trim().is_empty() || self.fallback_used.contains(&source_id) {
            return false;
        }
        let cached = self.source_releases.get(&source_id).is_some_and(|r| match r {
            Ok(rels) => rels.iter().any(|rel| {
                !rel.draft && self.source_channel_ok(&source_id, rel) && self.best_asset(rel, None).is_some()
            }),
            Err(_) => false,
        });
        if cached {
            self.fallback_used.insert(source_id.clone());
            self.toast_tone(format!("{why} Installing its release package instead."), 2);
            self.install_latest(&source_id);
            return true;
        }
        if self.source_rx.iter().any(|(s, _)| s == &source_id) {
            self.fallback_used.insert(source_id.clone());
            self.pending_installs.insert(source_id);
            self.toast_tone(format!("{why} Looking for a release package to install instead."), 2);
            return true;
        }
        false
    }

    /// Download/install the portable Windows cross-build tools and then build
    /// the install for Windows. Triggered by the user's confirmation.
    pub fn provision_cross_and_build(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        let Some(how) = crate::core::cross::cross_how(&install) else { return };
        let tools = crate::core::cross::tools_dir(&self.st);
        if crate::core::cross::ready(&tools, &how) || !crate::core::cross::needs_download(&how) {
            self.build_install_cross(id);
            return;
        }
        let tools2 = tools.clone();
        let how2 = how.clone();
        let task = Task::spawn_cancellable(format!("Windows cross-build tools"), move |tx, cancel| {
            let result = crate::core::cross::provision(&tools2, &how2, &tx, &cancel);
            let _ = tx.send(TaskMsg::Done(result.map(|_| "Windows cross-build tools ready.".to_string())));
        });
        self.spawn_task(task, Some(AfterTask::CrossTools(id.to_string())));
    }

    /// Start the first (MinGW) Windows-target build on Linux. Tool downloads
    /// happen automatically inside a cancellable task.
    pub fn start_cross_build(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        let Some(how) = crate::core::cross::cross_how(&install) else { return };
        let missing = crate::core::cross::host_missing(&how);
        if !missing.is_empty() {
            if self.activate_next.as_deref() == Some(id) {
                self.activate_next = None;
            }
            self.report_error(
                "Cross-build tools missing",
                format!(
                    "Building {} for Windows on Linux needs:\n\n{}",
                    install.name,
                    missing.iter().map(|(t, h)| format!("{t} → {h}")).collect::<Vec<_>>().join("\n")
                ),
            );
            return;
        }
        let tools = crate::core::cross::tools_dir(&self.st);
        if crate::core::cross::ready(&tools, &how) || !crate::core::cross::needs_download(&how) {
            self.build_install_cross(id);
            return;
        }
        self.provision_cross_and_build(id);
    }

    /// Second stage: MSVC ABI via cargo-xwin / clang-cl + Windows SDK.
    pub fn start_msvc_cross_build(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        let Some(how) = crate::core::cross::cross_how(&install) else { return };
        if !crate::core::cross::supports_msvc(&how) {
            return;
        }
        let tools = crate::core::cross::tools_dir(&self.st);
        if crate::core::cross::msvc_ready(&tools, &how) {
            self.build_install_msvc_cross(id);
            return;
        }
        let tools2 = tools.clone();
        let how2 = how.clone();
        let task = Task::spawn_cancellable(format!("MSVC cross-build tools"), move |tx, cancel| {
            let result = crate::core::cross::provision_msvc(&tools2, &how2, &tx, &cancel);
            let _ = tx.send(TaskMsg::Done(result.map(|_| "MSVC cross-build tools ready.".to_string())));
        });
        self.spawn_task(task, Some(AfterTask::XwinTools(id.to_string())));
    }

    pub fn build_install_msvc_cross(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        let Some(how) = crate::core::cross::cross_how(&install) else { return };
        let tools = crate::core::cross::tools_dir(&self.st);
        let name = install.name.clone();
        let task = Task::spawn_cancellable(format!("MSVC cross-build {name}"), move |tx, cancel| {
            let result = match crate::core::cross::msvc_cross_command(&tools, &install, &how) {
                Ok(cmd) => library::run_command(cmd, &tx, &cancel),
                Err(e) => Err(e),
            };
            let _ = tx.send(TaskMsg::Done(result.map(|_| "MSVC cross-build finished.".to_string())));
        });
        self.spawn_task(task, Some(AfterTask::BuildFinished(id.to_string())));
    }

    pub fn build_install_cross(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        let Some(how) = crate::core::cross::cross_how(&install) else { return };
        let tools = crate::core::cross::tools_dir(&self.st);
        let name = install.name.clone();
        let task = Task::spawn_cancellable(format!("Cross-build {name}"), move |tx, cancel| {
            let result = match crate::core::cross::cross_command(&tools, &install, &how) {
                Ok(cmd) => library::run_command(cmd, &tx, &cancel),
                Err(e) => Err(e),
            };
            let _ = tx.send(TaskMsg::Done(result.map(|_| "Cross-build finished.".to_string())));
        });
        self.spawn_task(task, Some(AfterTask::BuildFinished(id.to_string())));
    }

    pub fn build_install(&mut self, id: &str) {
        let Some(install) = self.install_by_id(id) else { return };
        let Some(how) = build_method(&install) else { return };
        self.cross_tried.remove(id);
        self.cross_msvc_tried.remove(id);
        let missing: Vec<_> = crate::core::toolkit::build_prereqs(&install).into_iter().filter(|p| !p.1).collect();
        if !missing.is_empty() {
            if self.st.os == Os::Linux
                && crate::core::cross::cross_how(&install).is_some()
                && crate::core::cross::windows_only(&install.path)
                && crate::core::cross::host_missing(&how).is_empty()
            {
                self.cross_tried.insert(id.to_string());
                self.start_cross_build(id);
                return;
            }
            if self.activate_next.as_deref() == Some(id) {
                self.activate_next = None;
            }
            let names = missing.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(", ");
            let why = format!("{} cannot be built because {} is missing on this PC.", install.name, names);
            if self.try_release_fallback(&install, &why) {
                return;
            }
            self.report_error(
                format!("Build tools missing for {}", install.name),
                format!(
                    "The build needs {}.\n\n{}",
                    names,
                    missing.iter().map(|p| format!("{} → {}", p.0, p.2)).collect::<Vec<_>>().join("\n")
                ),
            );
            return;
        }
        let task = Task::spawn_cancellable(format!("Build {}", install.name), move |tx, cancel| {
            let result = library::run_build(&install.path, &how, &tx, &cancel);
            let _ = tx.send(TaskMsg::Done(result.map(|_| "Build finished.".to_string())));
        });
        self.spawn_task(task, Some(AfterTask::BuildFinished(id.to_string())));
    }

    pub fn remove_install(&mut self, id: &str, delete_files: bool) {
        let Some(install) = self.install_by_id(id) else { return };
        if self.side_games.iter().any(|g| g.id == id) {
            self.report_error("Stop the build first", format!("{} is running. Stop it, then delete it.", install.name));
            return;
        }
        if self.st.library.active.as_deref() == Some(id) && self.game.is_some() {
            self.report_error(
                "Stop the game first",
                format!("{} is the active build and the game is running.\n\nStop the game, then delete the build.", install.name),
            );
            return;
        }
        if !delete_files {
            self.st.library.installs.retain(|i| i.id != id);
            if self.st.library.active.as_deref() == Some(id) {
                self.st.library.active = None;
            }
            self.st.save_library();
            let note = self.remove_build_shortcuts(&install.path);
            self.toast(format!("{} forgotten; its folder was kept.{note}", install.name));
            return;
        }
        let lib = self.st.library_dir();
        let managed = install.path.starts_with(&lib);
        let local = install.kind == InstallKind::Local;
        if !managed && !local {
            self.report_error(
                "This folder cannot be deleted here",
                format!(
                    "Build: {}\nFolder: {}\nLibrary folder: {}\n\nOnly builds inside the library, or a folder you added yourself, can be deleted from here.",
                    install.name,
                    install.path.display(),
                    lib.display()
                ),
            );
            return;
        }
        if !install.path.exists() {
            self.st.library.installs.retain(|i| i.id != id);
            self.st.save_library();
            let note = self.remove_build_shortcuts(&install.path);
            self.toast(format!("{} was already gone; the entry was removed.{note}", install.name));
            return;
        }
        if let Ok(real) = std::fs::canonicalize(&install.path) {
            let hit = self.protected_paths().into_iter().find(|p| p.starts_with(&real) || real == *p);
            if let Some(p) = hit {
                self.report_error(
                    "This folder holds the game, saves or settings",
                    format!(
                        "{} contains {}.\n\nDeleting it would remove the game, your saves or settings, so it was not deleted. Move or back up that folder first, or use \"Forget\" to drop it from the library and keep the files.",
                        install.path.display(),
                        p.display()
                    ),
                );
                return;
            }
            // A local build folder may keep its own saves/storage beside the
            // program (outside the launcher's known data paths). Never delete
            // a folder that directly holds them.
            let inside_saves: Vec<PathBuf> = find_named_dirs(&real, "saves", 4);
            if let Some(first) = inside_saves.first() {
                self.report_error(
                    "This folder holds saves",
                    format!(
                        "{} contains the saves folder {}.\n\nDeleting the build folder would delete your saves, so it was not deleted. Use \"Forget\" to remove it from the library and keep the files.",
                        install.path.display(),
                        first.display()
                    ),
                );
                return;
            }
        }
        let leftover = match &install.kind {
            InstallKind::Release { asset, .. } => Some(lib.join(".downloads").join(asset)),
            _ => None,
        };
        // A build's own caches go with it; its own data (prefix, saves) stays
        // and is listed under Settings → Storage.
        let own_cache = (install.isolation != Isolation::Shared).then(|| self.st.build_cache_dir(&install));
        let path = install.path.clone();
        let name = install.name.clone();
        let task = Task::spawn_cancellable(format!("Delete {name}"), move |tx, cancel| {
            match cleanup::delete_with_progress(&path, &tx, &cancel) {
                Ok((bytes, files)) => {
                    if path.starts_with(&lib)
                        && let Some(parent) = path.parent() {
                            let _ = std::fs::remove_dir(parent);
                        }
                    if let Some(archive) = &leftover
                        && archive.exists() {
                            let _ = std::fs::remove_file(archive);
                            let _ = tx.send(TaskMsg::Log(format!("Removed the leftover download {}", archive.display())));
                        }
                    if let Some(cache) = &own_cache
                        && cache.exists() {
                            match cleanup::delete(cache) {
                                Ok(b) => { let _ = tx.send(TaskMsg::Log(format!("Removed the build's own caches ({}).", util::human_bytes(b)))); }
                                Err(e) => { let _ = tx.send(TaskMsg::Log(format!("Could not remove the build's caches: {e}"))); }
                            }
                        }
                    let _ = tx.send(TaskMsg::Log("Saves, settings.ini, linux.env and backups were not touched.".into()));
                    let _ = tx.send(TaskMsg::Progress(1.0, "Deleted".into()));
                    let _ = tx.send(TaskMsg::Done(Ok(format!("{name} removed: {files} files, {} freed.", util::human_bytes(bytes)))));
                }
                Err(err) => {
                    let _ = tx.send(TaskMsg::Done(Err(err)));
                }
            }
        });
        self.spawn_task(task, Some(AfterTask::RemoveInstall(id.to_string())));
    }

    pub fn add_local_folder(&mut self, path: PathBuf) {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Local build".into());
        match self.st.library.register_local(&path, &name) {
            Some(id) => {
                self.st.save_library();
                self.toast(format!("Added {name} to the library."));
                if self.st.library.active.is_none() {
                    self.activate_install(&id);
                }
            }
            None => self.toast_tone(format!("{} is already in the library.", path.display()), 2),
        }
    }

    // ------------------------------------------------------------------
    // Components
    // ------------------------------------------------------------------

    pub fn scan_components(&mut self) {
        if self.scan_rx.is_some() {
            return;
        }
        let roots = components::scan_roots(self.st.game_exe().as_deref(), &self.st.root);
        let exclude = self.st.root.join("bin");
        let progress = self.scan_progress.clone();
        progress.store(0, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = std::sync::mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let never = std::sync::atomic::AtomicBool::new(false);
            let found = components::scan(&roots, &exclude, &never, |n| progress.store(n, std::sync::atomic::Ordering::Relaxed));
            let _ = tx.send(found);
            waker();
        });
        self.scan_rx = Some(rx);
    }

    /// Install components: the best copy on this PC, else the official download.
    pub fn auto_install(&mut self, ids: Vec<&'static str>) {
        if ids.is_empty() {
            self.toast("Every recommended component is already installed.");
            return;
        }
        let root = self.st.root.clone();
        let cache = self.st.base_cache_dir();
        let manifest_path = self.st.manifest_path();
        let mut found = self.comp_found.clone();
        let need_scan = !self.scan_done;
        let roots = components::scan_roots(self.st.game_exe().as_deref(), &self.st.root);
        let title = if ids.len() == 1 {
            format!("Install component {}", components::def(ids[0]).map(|d| d.name).unwrap_or(""))
        } else {
            format!("Install {} components", ids.len())
        };
        let task = Task::spawn_cancellable(title, move |tx, cancel| {
            if need_scan && ids.iter().any(|id| components::def(id).map(|d| !d.scan.is_empty()).unwrap_or(false)) {
                let _ = tx.send(TaskMsg::Progress(0.02, "Looking for copies on this PC".into()));
                found = components::scan(&roots, &root.join("bin"), &cancel, |_| {});
            }
            let ctx = components::Ctx { root: root.clone(), cache, manifest_path, tx: tx.clone(), cancel: cancel.clone() };
            let mut done = Vec::new();
            let mut failed = Vec::new();
            let n = ids.len().max(1) as f32;
            for (i, id) in ids.iter().enumerate() {
                let Some(def) = components::def(id) else { continue };
                let base = 0.05 + 0.95 * (i as f32 / n);
                let span = 0.95 / n;
                let local = def
                    .required
                    .first()
                    .and_then(|f| components::best_for(&found, id, f))
                    .or_else(|| if def.whole_dir { found.iter().find(|f| f.id == *id) } else { None });
                let result = match (local, &def.source) {
                    (Some(copy), _) => {
                        let _ = tx.send(TaskMsg::Log(format!("{}: using the copy at {}", def.name, copy.path.display())));
                        components::import(def, &copy.path.clone(), &ctx, &found)
                    }
                    (None, CompSource::Manual) => Err(format!("{}: no copy found on this PC; use Import…", def.name)),
                    (_, CompSource::BuiltIn { .. }) => Err(format!("{}: built into the build's larp.exe; update the build to get it", def.name)),
                    (None, _) => components::download_install(def, &ctx, (base, span)),
                };
                match result {
                    Ok(msg) => {
                        let _ = tx.send(TaskMsg::Log(format!("✔ {msg}")));
                        done.push(def.name);
                    }
                    Err(err) => {
                        let _ = tx.send(TaskMsg::Log(format!("✖ {}: {err}", def.name)));
                        failed.push(def.name);
                        if err == "cancelled" {
                            break;
                        }
                    }
                }
            }
            let _ = tx.send(TaskMsg::Progress(1.0, "Done".into()));
            let _ = tx.send(TaskMsg::Done(if failed.is_empty() {
                Ok(format!("Installed: {}", done.join(", ")))
            } else {
                Err(format!("{} failed ({}); see the log", failed.len(), failed.join(", ")))
            }));
        });
        self.spawn_task(task, Some(AfterTask::Components));
    }

    /// Components worth installing on this PC that are missing.
    /// Every component that can be fetched automatically and is not installed,
    /// NVIDIA-only ones included (Streamline, DLSS…).
    pub fn missing_all(&self) -> Vec<&'static str> {
        components::DEFS
            .iter()
            .filter(|d| !self.has_component(d.id))
            .filter(|d| !matches!(d.source, CompSource::BuiltIn { .. }))
            .filter(|d| !matches!(d.source, CompSource::Manual) || self.comp_found.iter().any(|f| f.id == d.id))
            .map(|d| d.id)
            .collect()
    }

    pub fn missing_recommended(&self) -> Vec<&'static str> {
        let vendor = self.hw.vendor().to_string();
        components::DEFS
            .iter()
            .filter(|d| match d.need {
                components::Need::Recommended => true,
                components::Need::Nvidia => vendor == "nvidia",
                components::Need::Optional => false,
            })
            .filter(|d| !self.has_component(d.id))
            // Built-in parts come with the build; nothing to install on their own.
            .filter(|d| !matches!(d.source, CompSource::BuiltIn { .. }))
            .filter(|d| !matches!(d.source, CompSource::Manual) || self.comp_found.iter().any(|f| f.id == d.id) || !self.scan_done)
            .map(|d| d.id)
            .collect()
    }

    pub fn import_component(&mut self, id: &str, from: PathBuf) {
        let Some(def) = components::def(id) else { return };
        let ctx_root = self.st.root.clone();
        let cache = self.st.base_cache_dir();
        let manifest_path = self.st.manifest_path();
        let found = self.comp_found.clone();
        let task = Task::spawn_cancellable(format!("Import component {}", def.name), move |tx, cancel| {
            let ctx = components::Ctx { root: ctx_root, cache, manifest_path, tx: tx.clone(), cancel };
            let result = components::import(def, &from, &ctx, &found);
            let _ = tx.send(TaskMsg::Done(result));
        });
        self.spawn_task(task, Some(AfterTask::Components));
    }

    pub fn remove_component(&mut self, id: &str, include_package: bool) {
        let Some(def) = components::def(id) else { return };
        match components::remove(def, &self.st.root, &self.st.manifest_path(), include_package) {
            Ok((n, bytes)) => self.toast(format!("Removed {}: {n} items, {} freed.", def.name, util::human_bytes(bytes))),
            Err(err) => self.report_error(format!("Could not remove {}", def.name), err),
        }
        // A removed upscaler must not stay selected in the launcher profile.
        if let Some(up) = def.upscaler
            && self.st.prefs.overrides.get("LARP_UPSCALER").map(String::as_str) == Some(up) {
                self.st.prefs.overrides.remove("LARP_UPSCALER");
                self.st.save_prefs();
                self.toast_tone(format!("{} removed; the launcher no longer selects it as the upscaler.", def.name), 2);
            }
        self.refresh_components();
    }

    // ------------------------------------------------------------------
    // Saves
    // ------------------------------------------------------------------

    pub fn back_up_saves(&mut self, reason: &str) {
        match saves::backup(&self.st, reason) {
            Ok((path, bytes)) => {
                self.copy_backup(&path);
                self.toast(format!(
                    "Saved {} ({}).",
                    path.file_name().unwrap_or_default().to_string_lossy(),
                    util::human_bytes(bytes)
                ))
            }
            Err(err) => self.report_error("Backup failed", err),
        }
        self.refresh_saves(true);
    }

    /// Merge every known save folder into the vault and link it back.
    pub fn share_saves(&mut self) {
        if self.saves_busy() {
            return;
        }
        for loc in self.save_info.locations.iter().filter(|l| l.exists && !l.linked) {
            let _ = saves::backup_location(&self.st, loc);
        }
        match saves::link_all(&self.st) {
            Ok((count, skipped)) => {
                let any_linked = count > 0 || self.save_info.locations.iter().any(|l| l.linked);
                if any_linked {
                    self.st.prefs.save_shared = true;
                    self.st.save_prefs();
                }
                if count == 0 && !any_linked {
                    self.toast_tone("No save folders could be linked yet. Start the game once, then try again.", 2);
                } else if skipped.is_empty() {
                    self.toast(format!("Shared saves are on: {count} folder(s) linked to the vault."));
                } else {
                    self.toast_tone(format!("Linked {count} folder(s). Skipped: {}", skipped.join("; ")), 2);
                }
            }
            Err(err) => self.report_error("Could not set up shared saves", err),
        }
        self.refresh_saves(true);
    }

    /// Give every linked build its own copy again.
    pub fn unlink_all_saves(&mut self) {
        if self.saves_busy() {
            return;
        }
        let mut count = 0;
        let mut failed = 0;
        for loc in self.save_info.locations.iter().filter(|l| l.linked) {
            match saves::unlink(&self.st, loc) {
                Ok(()) => count += 1,
                Err(_) => failed += 1,
            }
        }
        self.st.prefs.save_shared = false;
        self.st.save_prefs();
        self.toast(if failed == 0 {
            format!("Sharing stopped: {count} folder(s) now keep their own saves.")
        } else {
            format!("Stopped sharing {count} folder(s); {failed} could not be unlinked.")
        });
        self.refresh_saves(true);
    }

    pub fn export_saves(&mut self) {
        let dest = util::expand_path(self.saves_export.trim());
        if self.saves_export.trim().is_empty() {
            return;
        }
        match saves::export(&self.st, &dest) {
            Ok(bytes) => self.toast(format!("Exported {} to {}.", util::human_bytes(bytes), dest.display())),
            Err(err) => self.report_error("Could not export the saves", err),
        }
    }

    // ------------------------------------------------------------------
    // Files, folders, dialogs
    // ------------------------------------------------------------------

/// Open a native file dialog on a worker thread; the answer arrives in `poll`.
    pub fn pick(&mut self, pick: Pick) {
        if self.pick_rx.is_some() {
            return;
        }
        let start = match &pick {
            Pick::GameExe => self.st.game_exe().and_then(|p| p.parent().map(Path::to_path_buf)),
            Pick::SavesExport => util::expand_path(&self.saves_export).parent().map(Path::to_path_buf),
            Pick::LibraryDir | Pick::LibraryFolder => Some(self.st.library_dir()),
            _ => None,
        }
        .filter(|p| p.is_dir())
        .unwrap_or_else(util::home_dir);
        let (tx, rx) = std::sync::mpsc::channel();
        let waker = self.waker.clone();
        let export_name = util::expand_path(&self.saves_export).file_name().map(|n| n.to_string_lossy().to_string());
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new().set_directory(&start);
            let picked = match &pick {
                Pick::GameExe => dialog.set_title("Choose the game executable").add_filter("Game", &["exe", "xex"]).add_filter("All files", &["*"]).pick_file(),
                Pick::ComponentFile(_) => dialog.set_title("Choose a file that has the component").pick_file(),
                Pick::LibraryFolder => dialog.set_title("Add a build folder").pick_folder(),
                Pick::LibraryDir => dialog.set_title("Library folder").pick_folder(),
                Pick::DesktopIcon => dialog.set_title("Shortcut icon").add_filter("Images", &["png", "svg", "ico", "jpg"]).pick_file(),
                Pick::SavesExport => {
                    let d = dialog.set_title("Export saves to").add_filter("Zip", &["zip"]);
                    match export_name {
                        Some(n) => d.set_file_name(n).save_file(),
                        None => d.save_file(),
                    }
                }
                Pick::SavesImport => dialog.set_title("Import saves from").add_filter("Zip", &["zip"]).pick_file(),
                Pick::ProfileExport => dialog.set_title("Export launcher profile").add_filter("LLauncher profile", &["json"]).set_file_name("llauncher-profile.json").save_file(),
                Pick::ProfileImport => dialog.set_title("Import launcher profile").add_filter("LLauncher profile", &["json"]).pick_file(),
                Pick::BackupCopyDir => dialog.set_title("Also copy save backups to").pick_folder(),
                Pick::PerfExport => dialog
                    .set_title("Export the performance history")
                    .add_filter("CSV", &["csv"])
                    .set_file_name("llauncher-performance.csv")
                    .save_file(),
                Pick::BundleExport => dialog.set_title("Export LLauncher setup bundle").add_filter("LLauncher bundle", &["json"]).set_file_name("llauncher-bundle.json").save_file(),
                Pick::BundleImport => dialog.set_title("Import LLauncher setup bundle").add_filter("LLauncher bundle", &["json"]).pick_file(),
                Pick::ModPath(_) => dialog.set_title("Choose a mod or patch archive").add_filter("Archive", &["zip", "7z", "rar"]).pick_file(),
                Pick::SaveSyncDir => dialog.set_title("Choose a save sync folder").pick_folder(),
            };
            let _ = tx.send((pick, picked));
            waker();
        });
        self.pick_rx = Some(rx);
    }

    /// A file dialog came back with a path.
    pub fn picked(&mut self, pick: Pick, path: PathBuf) {
        match pick {
            Pick::GameExe => {
                self.st.prefs.game_exe = path.display().to_string();
                self.st.save_prefs();
                self.facts.at = None;
                self.toast(format!("Game: {}", path.display()));
            }
            Pick::ComponentFile(id) => self.import_component(&id, path),
            Pick::LibraryFolder => self.add_local_folder(path),
            Pick::LibraryDir => {
                self.st.prefs.library_dir = path.display().to_string();
                self.st.save_prefs();
                self.toast(format!("New builds go to {}.", path.display()));
            }
            Pick::DesktopIcon => self.desktop_icon = path.display().to_string(),
            Pick::SavesExport => {
                self.saves_export = path.display().to_string();
                self.export_saves();
            }
            Pick::SavesImport => self.saves_import = path.display().to_string(),
            Pick::ProfileExport => self.export_profile_file(&path),
            Pick::ProfileImport => self.read_profile_file(&path),
            Pick::BackupCopyDir => {
                self.st.prefs.backup_copy_dir = path.display().to_string();
                self.st.save_prefs();
                self.toast(format!("Save backups are also copied to {}.", path.display()));
            }
            Pick::PerfExport => {
                let mut csv = String::from("build,version,ended_utc,seconds,avg_fps,low_fps,p99_fps,samples,settings,exit,benchmark\n");
                for x in &self.st.prefs.sessions {
                    csv.push_str(&format!(
                        "{},{},{},{},{:.1},{:.1},{:.1},{},{},{},{}\n",
                        csv_field(&x.build_name),
                        csv_field(&x.version),
                        crate::core::perf::iso_utc(x.at),
                        x.secs,
                        x.avg,
                        x.low,
                        x.max,
                        x.samples,
                        csv_field(&x.settings),
                        csv_field(&x.exit),
                        if x.bench { 1 } else { 0 }
                    ));
                }
                match util::write_text(&path, &csv) {
                    Ok(()) => self.toast(format!("Exported {} session(s) to {}.", self.st.prefs.sessions.len(), path.display())),
                    Err(err) => self.error = Some(("Could not write the file".into(), err.to_string())),
                }
            }
            Pick::BundleExport => match crate::core::toolkit::export_bundle(&self.st).and_then(|text| util::write_text(&path, &text).map_err(|e| e.to_string())) {
                Ok(()) => self.toast(format!("Setup bundle saved to {}.", path.display())),
                Err(err) => self.report_error("Could not export the bundle", err),
            },
            Pick::BundleImport => match util::read_text(&path).ok_or_else(|| format!("{} could not be read", path.display())) {
                Ok(text) => match crate::core::toolkit::import_bundle(&mut self.st, &text) {
                    Ok(msg) => {
                        self.st.save_library();
                        self.st.save_prefs();
                        self.facts.at = None;
                        self.toast(msg);
                    }
                    Err(err) => self.report_error("Could not import the bundle", err),
                },
                Err(err) => self.report_error("Could not import the bundle", err),
            },
            Pick::ModPath(id) => match crate::core::toolkit::install_mod(&self.st, &id, &path) {
                Ok(msg) => self.toast(msg),
                Err(err) => self.report_error("Could not add the mod", err),
            },
            Pick::SaveSyncDir => {
                self.st.prefs.save_sync_dir = path.display().to_string();
                self.st.save_prefs();
                self.toast(format!("Save sync folder: {}.", path.display()));
            }
        }
    }

    /// Install the udev rule that grants the desktop session read access to
    /// game controller nodes (asks for administrator permission via pkexec).
    pub fn install_gamepad_rules(&mut self) {
        let dir = self.st.config_dir.clone();
        let task = Task::spawn_cancellable(format!("Controller permissions"), move |tx, _cancel| {
            let result = crate::core::gamepad::install(&dir);
            let _ = tx.send(TaskMsg::Done(result.map(|_| "Controller permissions fixed. Replug or restart the pad if it still has no input.".to_string())));
        });
        self.spawn_task(task, None);
    }

    pub fn open_path(&mut self, path: &Path) {
        if !path.exists() {
            self.toast_tone(format!("{} does not exist yet.", path.display()), 2);
            return;
        }
        cleanup::open_folder(path);
    }

    pub fn edit_file(&mut self, path: &Path) {
        if !path.exists() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, "");
        }
        open_url(&path.display().to_string());
    }

    // ------------------------------------------------------------------
    // Confirmations
    // ------------------------------------------------------------------

    pub fn execute_confirm(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::StopGame => {
                self.stop_game();
                self.toast("Game stopped.");
            }
            ConfirmAction::DeleteAccount(slug) => {
                if let Some(pos) = self.st.accounts.entries.iter().position(|a| a.slug == slug) {
                    let account = self.st.accounts.entries.remove(pos);
                    let dir = self.st.accounts_root.join(&account.slug);
                    if dir.exists() {
                        let _ = std::fs::remove_dir_all(&dir);
                    }
                    if self.st.prefs.account.as_deref() == Some(account.slug.as_str()) {
                        self.st.prefs.account = None;
                        self.after_account_switch();
                    }
                    self.st.save_accounts();
                    self.st.save_prefs();
                    self.toast(format!("Removed account {}.", account.name));
                }
            }
            ConfirmAction::ClearCache(path, label) => {
                match cleanup::delete(&path) {
                    Ok(bytes) => self.toast(format!("Deleted {label} ({}).", util::human_bytes(bytes))),
                    Err(err) => self.report_error(format!("Could not delete {label}"), format!("Folder: {}\n\n{err}", path.display())),
                }
                self.sizes.invalidate();
            }
            ConfirmAction::RestoreBackup(path, label) => match builds::restore_backup(&path, &self.st.root) {
                Ok(count) => {
                    self.toast(format!("Restored {count} files from {label}."));
                    self.verify_exe();
                    self.sync_library_versions();
                    self.facts.at = None;
                }
                Err(err) => self.report_error(
                    format!("Could not restore {label}"),
                    format!("Archive: {}\nTarget: {}\n\n{err}", path.display(), self.st.root.display()),
                ),
            },
            ConfirmAction::InstallRelease { tag, asset, url } => self.spawn_install(tag, asset, url),
            ConfirmAction::ApplyPreset(id) => self.apply_preset(&id),
            ConfirmAction::ResetSettings => self.reset_settings(),
            ConfirmAction::RunSetup => self.run_setup(),
            ConfirmAction::RemoveDesktop(paths) => {
                let messages = desktop::remove(&paths);
                self.toast(messages.join("; "));
            }
            ConfirmAction::EnablePortable(root) => self.enable_portable(&root),
            ConfirmAction::ApplySmart => {
                let plan = self.smart_plan();
                let name = plan.gpu.as_ref().map(|g| g.short.clone()).unwrap_or_default();
                self.apply_recs(&plan.recs, &format!("Smart Tune for {name}"));
            }
            ConfirmAction::RemoveComponent { id, include_package } => self.remove_component(&id, include_package),
            ConfirmAction::RemoveAllComponents => {
                let manifest = components::Manifest::load(&self.st.manifest_path());
                let ids: Vec<String> = manifest.installed.keys().cloned().collect();
                for id in ids {
                    self.remove_component(&id, false);
                }
            }
            ConfirmAction::DeleteBackup(path) => match std::fs::remove_file(&path) {
                Ok(()) => {
                    self.facts.at = None;
                    self.toast("Rollback archive deleted.");
                }
                Err(err) => self.report_error("Could not delete the rollback archive", format!("Archive: {}\n\n{err}", path.display())),
            },
            ConfirmAction::DeletePaths(paths, label) => {
                let mut freed = 0;
                let mut errors = Vec::new();
                for p in paths {
                    match cleanup::delete(&p) {
                        Ok(bytes) => freed += bytes,
                        Err(err) => errors.push(err),
                    }
                }
                self.facts.at = None;
                self.sizes.invalidate();
                if errors.is_empty() {
                    self.toast(format!("Deleted {label}: {} freed.", util::human_bytes(freed)));
                } else {
                    self.report_error(
                        format!("Could not delete all of {label}"),
                        format!("{} freed before the delete stopped.\n\n{}", util::human_bytes(freed), errors.join("\n\n")),
                    );
                }
            }
            ConfirmAction::RemoveInstall { id, delete_files } => self.remove_install(&id, delete_files),
            ConfirmAction::RemoveSource(id) => {
                self.st.library.sources.retain(|s| s.id != id || s.origin == Origin::Builtin);
                self.st.save_library();
                self.source_releases.remove(&id);
                self.toast("Source removed (its installed builds stay until you delete them).");
            }
            ConfirmAction::BuildInstall(id) => self.build_install(&id),
            ConfirmAction::CleanClone(id) => self.clean_clone(&id),
            ConfirmAction::UnlinkSaves(key) => {
                let Some(loc) = self.save_info.locations.iter().find(|l| l.saves == key).cloned() else {
                    self.toast_tone("That save folder is no longer listed.", 2);
                    return;
                };
                if self.saves_busy() {
                    return;
                }
                match saves::unlink(&self.st, &loc) {
                    Ok(()) => self.toast(format!("{} now keeps its own saves again.", loc.label)),
                    Err(err) => self.report_error("Could not unlink", err),
                }
            }
            ConfirmAction::ShareSaves => self.share_saves(),
            ConfirmAction::ShareSaveFolder(path) => {
                let Some(loc) = self.save_info.locations.iter().find(|l| l.saves == path).cloned() else {
                    self.toast_tone("That save folder is no longer listed.", 2);
                    return;
                };
                if self.saves_busy() {
                    return;
                }
                let _ = saves::backup_location(&self.st, &loc);
                match saves::link(&self.st, &loc) {
                    Ok(()) => {
                        self.st.prefs.save_shared = true;
                        self.st.save_prefs();
                        self.toast(format!("{} now uses the shared save vault.", loc.label));
                    }
                    Err(err) => self.report_error("Could not share the folder", err),
                }
            }
            ConfirmAction::UnlinkAllSaves => self.unlink_all_saves(),
            ConfirmAction::RestoreSaveBackup(..) | ConfirmAction::ImportSaves(_) | ConfirmAction::WipeSaves(_) if self.saves_busy() => {}
            ConfirmAction::RestoreSaveBackup(path, name) => match saves::restore(&self.st, &path) {
                Ok(count) => self.toast(format!("Restored {count} files from {name} into {}.", saves::restore_target(&self.st).display())),
                Err(err) => self.report_error(format!("Could not restore {name}"), format!("Archive: {}\n\n{err}", path.display())),
            },
            ConfirmAction::DeleteSaveBackup(path) => match std::fs::remove_file(&path) {
                Ok(()) => self.toast("Save backup deleted."),
                Err(err) => self.report_error("Could not delete the backup", err.to_string()),
            },
            ConfirmAction::ImportSaves(path) => match saves::import(&self.st, &path) {
                Ok((count, safety)) => self.toast(match safety {
                    Some(backup) => format!(
                        "Imported {count} files. The previous saves were backed up as {}.",
                        backup.file_name().unwrap_or_default().to_string_lossy()
                    ),
                    None => format!("Imported {count} files."),
                }),
                Err(err) => self.report_error("Could not import the saves", err),
            },
            ConfirmAction::CopySavesInto(id) => self.copy_saves_into(&id),
            ConfirmAction::SetIsolation(id, mode) => {
                self.set_isolation(&id, mode);
            }
            ConfirmAction::IsolateAndStart(id) => {
                if self.set_isolation(&id, Isolation::Separate) {
                    self.start_side(&id);
                }
            }
            ConfirmAction::ClearBuildCaches(id, paths) => {
                if self.is_running(&id) || self.clash_with_running(&id).is_some() {
                    self.report_error("Caches in use", "A running game uses these caches. Stop it first.");
                } else {
                    let mut freed = 0;
                    let mut errors = Vec::new();
                    for p in paths {
                        match cleanup::delete(&p) {
                            Ok(b) => freed += b,
                            Err(e) => errors.push(e),
                        }
                    }
                    self.sizes.invalidate();
                    if errors.is_empty() {
                        self.toast(format!("Caches cleared: {} freed. The next start rebuilds them.", util::human_bytes(freed)));
                    } else {
                        self.report_error("Could not clear every cache", errors.join("\n\n"));
                    }
                }
            }
            ConfirmAction::DeleteBuildLeftover(dir) => self.delete_build_data(&dir),
            ConfirmAction::QuitAndStop => self.quit(),
            ConfirmAction::RemoveInstallWithData(id) => {
                if let Some(install) = self.install_by_id(&id) {
                    self.delete_data_after = Some((id.clone(), self.st.build_data_dir(&install)));
                    self.remove_install(&id, true);
                }
            }
            ConfirmAction::ImportProfile => {
                if let Some(values) = self.profile_import.take() {
                    let n = values.len();
                    self.st.prefs.overrides = values;
                    self.st.save_prefs();
                    self.facts.at = None;
                    self.toast(format!("Imported a launcher profile with {n} values. Your files were not changed."));
                }
            }
            ConfirmAction::WipeSaves(dir) => match saves::wipe(&self.st, &dir) {
                Ok((backup, n)) => self.toast(format!(
                    "Deleted {n} save entries. A copy was kept as {} (Saves → Backups).",
                    backup.file_name().unwrap_or_default().to_string_lossy()
                )),
                Err(err) => self.report_error("Could not delete the saves", err),
            },
            ConfirmAction::PruneSaveBackups => {
                let n = saves::prune_backups(&self.st, 5);
                self.toast(format!("Deleted {n} old backup(s); the newest 5 were kept."));
            }
            ConfirmAction::InstallAllComponents => {
                let ids = self.missing_all();
                self.auto_install(ids);
            }
            ConfirmAction::ExportProfile => self.export_profile(),
            ConfirmAction::ClearProfile => {
                let n = self.st.prefs.overrides.len();
                self.st.prefs.overrides.clear();
                self.st.save_prefs();
                self.facts.at = None;
                self.toast_tone(format!("Launcher profile cleared ({n} values); your files decide again."), 5);
            }
        }
        self.refresh_saves(true);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn install_worker(
    tx: std::sync::mpsc::Sender<TaskMsg>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    tag: String,
    asset: String,
    url: String,
    sums_url: Option<String>,
    cache: PathBuf,
    root: PathBuf,
    keep_download: bool,
) {
    let target = cache.join("updates").join(&asset);
    let _ = tx.send(TaskMsg::Log(format!("Downloading {asset}")));
    let result = if target.is_file() && sums_url.is_some() {
        let _ = tx.send(TaskMsg::Log("Using the package already downloaded (checksum is verified below).".into()));
        Ok(())
    } else {
        builds::download_cancellable(&url, &target, Some(&cancel), |p| {
            let _ = tx.send(TaskMsg::Progress(p.fraction * 0.88, p.stage.clone()));
        })
    };
    if let Err(err) = result {
        let _ = tx.send(TaskMsg::Done(Err(err)));
        return;
    }
    if let Some(sums_url) = sums_url {
        let _ = tx.send(TaskMsg::Progress(0.9, "Verifying checksum".into()));
        let sums_path = cache.join("updates").join("SHA256SUMS.txt");
        if builds::download(&sums_url, &sums_path, |_| {}).is_ok()
            && let Some(text) = util::read_text(&sums_path) {
                let sums = builds::parse_sums(&text);
                let expected = sums.iter().find(|(name, _)| name == &asset).map(|(_, h)| h.clone());
                match (expected, util::sha256_file(&target)) {
                    (Some(expected), Ok(actual)) => {
                        if expected != actual {
                            let _ = std::fs::remove_file(&target);
                            let _ = tx.send(TaskMsg::Done(Err(format!("checksum mismatch for {asset}: expected {expected}, got {actual}"))));
                            return;
                        }
                        let _ = tx.send(TaskMsg::Log("SHA-256 verified.".into()));
                    }
                    (None, _) => {
                        let _ = tx.send(TaskMsg::Log("No checksum listed for this asset; installing unverified.".into()));
                    }
                    (_, Err(err)) => {
                        let _ = tx.send(TaskMsg::Log(format!("Could not hash the download: {err}")));
                    }
                }
            }
    }
    let _ = tx.send(TaskMsg::Progress(0.92, "Installing".into()));
    match builds::install_zip(&target, &root, &cache, &tag, |p| {
        let _ = tx.send(TaskMsg::Progress(0.92 + p.fraction * 0.08, p.stage.clone()));
    }) {
        Ok(report) => {
            let _ = tx.send(TaskMsg::Log(format!("Installed {} files ({} user files kept).", report.files, report.skipped.len())));
            if let Some(backup) = report.backup {
                let _ = tx.send(TaskMsg::Log(format!("Rollback archive: {}", backup.display())));
            }
            if !keep_download {
                let _ = std::fs::remove_file(&target);
                let _ = tx.send(TaskMsg::Log("Removed the downloaded package (Settings: keep downloads).".into()));
            }
            let _ = tx.send(TaskMsg::Progress(1.0, "Done".into()));
            let _ = tx.send(TaskMsg::Done(Ok(format!("{tag} installed."))));
        }
        Err(err) => {
            let _ = tx.send(TaskMsg::Done(Err(err)));
        }
    }
}

pub fn build_method(install: &Install) -> Option<String> {
    if let Layout::Source { build } = &install.layout {
        return Some(build.clone());
    }
    if !matches!(install.kind, InstallKind::Clone { .. }) {
        return None;
    }
    if let Some(how) = library::source_build_marker(&install.path) {
        return Some(how);
    }
    None
}

pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { format!("account-{}", util::now_secs()) } else { out }
}

/// Open a link or file with the desktop's default handler.
pub fn open_url(url: &str) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(windows)]
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
}

/// Copy every settings.ini (and its launcher backup) below `from` to the same
/// place below `to`, without overwriting. Returns how many were copied.
fn copy_settings_files(from: &Path, to: &Path) -> usize {
    let mut n = 0;
    let Ok(entries) = std::fs::read_dir(from) else { return 0 };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().map(|f| f == "saves" || f == "storage").unwrap_or(false) {
                continue;
            }
            n += copy_settings_files(&p, &to.join(e.file_name()));
        } else if p.file_name().map(|f| f == "settings.ini").unwrap_or(false) {
            let dest = to.join("settings.ini");
            if !dest.exists() && std::fs::create_dir_all(to).is_ok() && std::fs::copy(&p, &dest).is_ok() {
                n += 1;
            }
        }
    }
    n
}

/// Folders called `name` below `root`, at most `depth` levels down.
fn find_named_dirs(root: &Path, name: &str, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else { return out };
    for e in entries.flatten() {
        let p = e.path();
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        if e.file_name() == name {
            out.push(p);
        } else if depth > 0 && e.file_name() != "pfx" {
            out.extend(find_named_dirs(&p, name, depth - 1));
        }
    }
    out
}

/// Delete everything under `root` except folders named `saves` or `storage`
/// (links are removed as links, never followed). Returns whether anything was
/// kept; removes `root` itself when nothing is kept.
fn prune_keeping_saves(root: &Path) -> Result<bool, String> {
    fn walk(path: &Path) -> Result<bool, String> {
        let mut kept = false;
        let entries = std::fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                let _ = std::fs::remove_file(&p).or_else(|_| std::fs::remove_dir(&p));
                continue;
            }
            if ft.is_dir() {
                if name == "saves" || name == "storage" {
                    kept = true;
                    continue;
                }
                if walk(&p)? {
                    kept = true;
                } else {
                    let _ = std::fs::remove_dir(&p);
                }
            } else {
                std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            }
        }
        Ok(kept)
    }
    let kept = walk(root)?;
    if !kept {
        let _ = std::fs::remove_dir(root);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_storage_copies_settings_but_not_saves() {
        let root = std::env::temp_dir().join(format!("llauncher-iso-{}", std::process::id()));
        let from = root.join("shared").join("data");
        let to = root.join("build").join("data");
        std::fs::create_dir_all(from.join("7952987A").join("saves")).unwrap();
        std::fs::write(from.join("7952987A").join("settings.ini"), "upscaler = fsr\n").unwrap();
        std::fs::write(from.join("7952987A").join("saves").join("slot1.sav"), "x").unwrap();

        assert_eq!(copy_settings_files(&from, &to), 1);
        assert_eq!(std::fs::read_to_string(to.join("7952987A").join("settings.ini")).unwrap(), "upscaler = fsr\n");
        assert!(!to.join("7952987A").join("saves").exists());
        // An existing copy is never overwritten.
        std::fs::write(to.join("7952987A").join("settings.ini"), "mine\n").unwrap();
        assert_eq!(copy_settings_files(&from, &to), 0);
        assert_eq!(std::fs::read_to_string(to.join("7952987A").join("settings.ini")).unwrap(), "mine\n");

        // Leftover cleanup finds save folders to back up, but not inside the prefix.
        std::fs::create_dir_all(root.join("shared").join("pfx").join("saves")).unwrap();
        let found = find_named_dirs(&root.join("shared"), "saves", 4);
        assert_eq!(found, vec![from.join("7952987A").join("saves")]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Two builds with separate folders that both link their saves to the
    /// vault share saves; deleting one build's data must keep the vault.
    #[cfg(unix)]
    #[test]
    fn vault_links_are_seen_as_shared_and_never_cleared() {
        let root = std::env::temp_dir().join(format!("llauncher-vault-{}", std::process::id()));
        let vault = root.join("vault").join("saves");
        std::fs::create_dir_all(&vault).unwrap();
        std::fs::write(vault.join("slot1.sav"), "progress").unwrap();
        let a = root.join("a");
        let b = root.join("b");
        let c = root.join("c");
        for build in [&a, &b] {
            std::fs::create_dir_all(build.join("data").join("7952987A")).unwrap();
            std::os::unix::fs::symlink(&vault, build.join("data").join("7952987A").join("saves")).unwrap();
        }
        std::fs::create_dir_all(c.join("data").join("7952987A").join("saves")).unwrap();

        let real = |d: &Path| saves::saves_under(d).iter().map(|p| saves::real_path(p)).collect::<Vec<_>>();
        assert_eq!(real(&a), real(&b), "both builds resolve to the vault");
        assert_ne!(real(&a), real(&c), "a build with its own saves does not clash");

        // Leftover cleanup skips linked save folders (they are not zipped and
        // cleared), and deleting the folder removes only the link.
        assert!(find_named_dirs(&a, "saves", 4).is_empty());
        cleanup::delete(&a).unwrap();
        assert!(vault.join("slot1.sav").is_file(), "the vault survives deleting a linked build");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn deleting_data_keeps_saves_and_storage() {
        let root = std::env::temp_dir().join(format!("llauncher-keep-saves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("7952987A").join("saves")).unwrap();
        std::fs::create_dir_all(root.join("7952987A").join("storage")).unwrap();
        std::fs::create_dir_all(root.join("temp")).unwrap();
        std::fs::write(root.join("7952987A").join("saves").join("slot.sav"), b"progress").unwrap();
        std::fs::write(root.join("7952987A").join("storage").join("cloud.dat"), b"cloud").unwrap();
        std::fs::write(root.join("settings.ini"), b"key = value").unwrap();
        std::fs::write(root.join("temp").join("junk"), b"junk").unwrap();
        assert!(prune_keeping_saves(&root).unwrap());
        assert!(root.join("7952987A").join("saves").join("slot.sav").is_file());
        assert!(root.join("7952987A").join("storage").join("cloud.dat").is_file());
        assert!(!root.join("settings.ini").exists());
        assert!(!root.join("temp").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Copy a folder tree (files are overwritten). Returns how many files were copied.
fn copy_tree(from: &Path, to: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut n = 0;
    for e in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?.flatten() {
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            n += copy_tree(&p, &dest)?;
        } else {
            std::fs::copy(&p, &dest).map_err(|err| format!("{} → {}: {err}", p.display(), dest.display()))?;
            n += 1;
        }
    }
    Ok(n)
}

/// Quote one CSV field when it holds a comma or a quote.
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}
