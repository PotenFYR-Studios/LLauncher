//! Launcher state: where things are, what the user chose, which accounts exist.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::platform::{self, Os};
use crate::util;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Stable,
    Test,
    All,
}

impl Channel {
    pub fn label(self) -> &'static str {
        match self {
            Channel::Stable => "Stable releases",
            Channel::Test => "Test builds",
            Channel::All => "Everything",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub game_exe: String,
    pub account: Option<String>,
    pub channel: Channel,
    pub last_tab: String,
    pub desktop_name: String,
    pub desktop_comment: String,
    pub icon_png: String,
    pub console: String,
    pub extra_args: String,
    pub portable: bool,
    pub portable_root: String,
    pub follow_log: bool,
    pub show_log: bool,
    pub onboarded: bool,
    pub stream_budget: String,
    pub card_budget: String,
    pub ui_scale: f32,
    pub linux_proton: String,
    pub win_proton: String,
    pub theme: String,
    pub show_prerelease_warning: bool,
    /// Animated lighting and effects.
    pub animations: bool,
    /// Strength of the background lighting, 0..1.5.
    pub effects: f32,
    pub auto_check_updates: bool,
    /// Keep release zips after a successful install.
    pub keep_downloads: bool,
    /// Show every platform's package in the Updates list (persisted).
    pub all_flavors: bool,
    pub smart_goal: String,
    /// Pinned render GPU name; empty = the fastest.
    pub render_gpu: String,
    pub github_token: String,
    /// Where library builds and clones go; empty = the per-user data folder.
    pub library_dir: String,
    /// Pass the game path as the first argument to script-layout builds.
    pub pass_game_arg: bool,
    pub shallow_clones: bool,
    pub install_history: Vec<HistoryEntry>,
    /// Custom save-vault folder; empty = `…/llauncher/save-vault`.
    pub save_vault: String,
    /// The user has set up the shared save vault.
    pub save_shared: bool,
    /// Copy the shared saves before every launch.
    pub save_auto_backup: bool,
    /// Refresh the PortWatch tracker in the background.
    pub portwatch_auto: bool,
    /// Minutes between automatic PortWatch refreshes.
    pub portwatch_interval_min: u64,
    /// Unix time of the last successful refresh.
    pub portwatch_last: u64,
    /// Show a tray icon (StatusNotifierItem on Linux, notification area on Windows).
    pub tray_enabled: bool,
    /// Hide the window when a game starts, leaving the tray icon.
    pub minimize_to_tray: bool,
    /// The launcher's own profile: `LARP_*` values chosen in the launcher.
    /// They are applied to every launch with the highest priority and are
    /// never written into linux.env or settings.ini unless asked to.
    pub overrides: std::collections::BTreeMap<String, String>,
    /// Also write launcher changes into settings.ini / linux.env.
    pub write_config: bool,
    /// After a new build is installed, install its missing recommended components.
    pub auto_components: bool,
    /// Each build remembers its own launcher profile (switching builds swaps it).
    pub per_build_profiles: bool,
    /// Clear shader caches of builds not played for this many days (0 = never).
    pub auto_clean_days: u32,
    pub last_auto_clean: u64,
    /// Smart cleanup keeps at least this many GB free on the cache drive by
    /// clearing the caches least likely to be used again (0 = off).
    pub min_free_gb: u32,
    /// When each build was last played (install id → unix seconds).
    pub last_played: std::collections::BTreeMap<String, u64>,
    /// Shader worker threads (0 = all logical cores).
    pub shader_jobs: u32,
    /// Recent play sessions with frame-rate statistics, newest last.
    pub sessions: Vec<crate::core::perf::Session>,
    /// Desktop notifications (update found, install done, crash) when the
    /// window is hidden or unfocused.
    pub notifications: bool,
    /// Back up saves every this many hours (0 = only before launches).
    pub backup_every_hours: u32,
    pub last_scheduled_backup: u64,
    /// Also copy every backup here (a second drive, a synced folder…).
    pub backup_copy_dir: String,
    /// Folder for syncing save backup snapshots in both directions.
    pub save_sync_dir: String,
    /// Length of a benchmark run in seconds.
    pub bench_secs: u32,
    /// The old managed block of linux.env was moved into `overrides`.
    pub migrated_managed_block: bool,
    /// One-time repair of empty per-build profiles written by older builds.
    pub profiles_migrated: bool,
    /// Video -> All options selected section.
    pub options_section: String,
    pub pw_query: String,
    pub pw_gpu: String,
    pub pw_tier: String,
    pub pw_sort: String,
    pub pw_unavailable: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub tag: String,
    pub asset: String,
    pub at: u64,
    pub ok: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            game_exe: String::new(),
            account: None,
            channel: Channel::Stable,
            last_tab: "play".into(),
            desktop_name: "GTA VI (Larp)".into(),
            desktop_comment: "Launch GTA VI through Larp".into(),
            icon_png: String::new(),
            console: "default".into(),
            extra_args: String::new(),
            portable: false,
            portable_root: String::new(),
            follow_log: true,
            show_log: true,
            onboarded: false,
            stream_budget: String::new(),
            card_budget: String::new(),
            ui_scale: 1.0,
            linux_proton: String::new(),
            win_proton: String::new(),
            theme: "neon".into(),
            show_prerelease_warning: true,
            animations: true,
            effects: 1.0,
            auto_check_updates: true,
            keep_downloads: false,
            all_flavors: false,
            smart_goal: "balanced".into(),
            render_gpu: String::new(),
            github_token: String::new(),
            library_dir: String::new(),
            pass_game_arg: true,
            shallow_clones: true,
            install_history: Vec::new(),
            save_vault: String::new(),
            save_shared: false,
            save_auto_backup: true,
            portwatch_auto: true,
            portwatch_interval_min: 30,
            portwatch_last: 0,
            tray_enabled: true,
            minimize_to_tray: true,
            overrides: Default::default(),
            write_config: false,
            auto_components: true,
            per_build_profiles: true,
            auto_clean_days: 0,
            last_auto_clean: 0,
            min_free_gb: 10,
            last_played: Default::default(),
            shader_jobs: 0,
            sessions: Vec::new(),
            notifications: true,
            backup_every_hours: 0,
            last_scheduled_backup: 0,
            backup_copy_dir: String::new(),
            save_sync_dir: String::new(),
            bench_secs: 120,
            migrated_managed_block: false,
            profiles_migrated: false,
            options_section: String::new(),
            pw_query: String::new(),
            pw_gpu: "all".into(),
            pw_tier: "all".into(),
            pw_sort: "rank".into(),
            pw_unavailable: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub slug: String,
    pub note: String,
    pub created: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Accounts {
    pub entries: Vec<Account>,
}

#[derive(Clone)]
pub struct State {
    pub root: PathBuf,
    pub os: Os,
    pub config_dir: PathBuf,
    pub linux_env: PathBuf,
    pub prefs: Prefs,
    pub prefs_path: PathBuf,
    pub accounts: Accounts,
    pub accounts_path: PathBuf,
    pub accounts_root: PathBuf,
    pub library: crate::library::Library,
    pub library_path: PathBuf,
}

impl State {
    pub fn load() -> Self {
        let os = Os::detect();
        let config_dir = platform::default_config_dir();
        let library_path = config_dir.join("library.json");
        let mut library = crate::library::Library::load(&library_path);
        let root = resolve_root(&mut library, &library_path);
        let prefs_path = config_dir.join("launcher.json");
        let prefs: Prefs = util::read_text(&prefs_path)
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();

        let accounts_path = config_dir.join("accounts.json");
        let accounts: Accounts = util::read_text(&accounts_path)
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();

        let portable_root = if prefs.portable && !prefs.portable_root.trim().is_empty() {
            Some(util::expand_path(&prefs.portable_root))
        } else {
            None
        };

        let linux_env = match &portable_root {
            Some(p) => p.join("config").join("linux.env"),
            None => config_dir.join("linux.env"),
        };

        let accounts_root = match &portable_root {
            Some(p) => p.join("accounts"),
            None => {
                let parent = platform::default_data_dir()
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(platform::default_data_dir);
                parent.join("larp-accounts")
            }
        };

        let mut state = Self {
            root,
            os,
            config_dir,
            linux_env,
            prefs,
            prefs_path,
            accounts,
            accounts_path,
            accounts_root,
            library,
            library_path,
        };
        if state.prefs.portable && state.prefs.portable_root.trim().is_empty() {
            let fallback = state.default_portable_root();
            state.prefs.portable_root = fallback.display().to_string();
            state.linux_env = fallback.join("config").join("linux.env");
            state.accounts_root = fallback.join("accounts");
        }
        // One-time repair: older launchers stored an empty `{}` profile for
        // never-configured builds, which then wiped the saved launcher options
        // on load. Treat those as unset; later empty profiles are intentional.
        let mut profiles_changed = false;
        if !state.prefs.profiles_migrated {
            for install in &mut state.library.installs {
                if install.profile.as_ref().is_some_and(|p| p.is_empty()) {
                    install.profile = None;
                    profiles_changed = true;
                }
            }
            state.prefs.profiles_migrated = true;
        }
        // With per-build profiles on, the active build's own profile wins over
        // the global copy left in launcher.json — unless the stored profile is
        // an empty placeholder while the global one has values (stale data).
        if state.prefs.per_build_profiles
            && let Some(profile) = state.library.active_install().and_then(|i| i.profile.clone())
            && (!profile.is_empty() || state.prefs.overrides.is_empty())
        {
            state.prefs.overrides = profile;
        }
        // Forget history of builds that were deleted; a stale id shows up as
        // "last played" for something that is no longer installed.
        let before = state.prefs.last_played.len();
        state.prefs.last_played.retain(|id, _| state.library.installs.iter().any(|i| &i.id == id));
        if state.prefs.last_played.len() != before || profiles_changed {
            if profiles_changed {
                let _ = state.library.save(&state.library_path);
            }
            state.save_prefs();
        }
        state
    }

    pub fn save_prefs(&mut self) {
        if let Ok(text) = serde_json::to_string_pretty(&self.prefs) {
            let _ = util::write_text(&self.prefs_path, &text);
        }
        // Keep the active build's own copy of the launcher profile in step
        // with what was just saved (all profile edits go through here).
        if self.prefs.per_build_profiles
            && let Some(id) = self.library.active.clone()
        {
            let overrides = self.prefs.overrides.clone();
            if let Some(install) = self.library.installs.iter_mut().find(|i| i.id == id)
                && install.profile.as_ref() != Some(&overrides)
            {
                install.profile = Some(overrides);
                let _ = self.library.save(&self.library_path);
            }
        }
    }

    pub fn save_library(&self) {
        let _ = self.library.save(&self.library_path);
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.config_dir.join("components.json")
    }

    pub fn library_dir(&self) -> PathBuf {
        if !self.prefs.library_dir.trim().is_empty() {
            return util::expand_path(&self.prefs.library_dir);
        }
        platform::default_data_dir()
            .parent()
            .map(|p| p.join("llauncher").join("builds"))
            .unwrap_or_else(|| self.config_dir.join("builds"))
    }

    /// Point the launcher at another build folder (activating a library build).
    pub fn set_root(&mut self, root: PathBuf) {
        self.root = root;
    }

    pub fn save_accounts(&self) {
        if let Ok(text) = serde_json::to_string_pretty(&self.accounts) {
            let _ = util::write_text(&self.accounts_path, &text);
        }
    }

    pub fn default_portable_root(&self) -> PathBuf {
        let parent = self.root.parent().map(Path::to_path_buf).unwrap_or_else(|| self.root.clone());
        parent.join("Larp-Portable")
    }

    /// Game data for the active build: its own generic folder for a
    /// non-Larp build, otherwise the common folder or the build's own one
    /// when it uses separate storage.
    pub fn data_dir(&self) -> PathBuf {
        match self.library.active_install() {
            Some(i) if i.layout != crate::library::Layout::Larp => self.generic_data_dir(i),
            Some(i) => self.build_data_dir(i),
            None => self.base_data_dir(),
        }
    }

    /// Caches for the active build (shared, or its own).
    pub fn cache_dir(&self) -> PathBuf {
        match self.library.active_install() {
            Some(i) => self.build_cache_dir(i),
            None => self.base_cache_dir(),
        }
    }

    pub fn build_data_dir(&self, install: &crate::library::Install) -> PathBuf {
        match install.isolation {
            crate::library::Isolation::Separate => self.base_data_dir().join("builds").join(&install.id),
            _ => self.base_data_dir(),
        }
    }

    /// Data root for a build that does not use the Larp layout: its own folder
    /// under the shared data root, so its saves/settings never mix with the
    /// Larp layer's files there.
    pub fn generic_data_dir(&self, install: &crate::library::Install) -> PathBuf {
        self.base_data_dir().join("builds").join(&install.id)
    }

    /// Wine prefix for a build that does not use the Larp layout. It is kept
    /// outside its data root and caches: wrappers such as VODKA refuse
    /// overlapping data, prefix and cache folders.
    pub fn generic_prefix_dir(&self, install: &crate::library::Install) -> PathBuf {
        match install.isolation {
            crate::library::Isolation::Separate => self.base_data_dir().join("prefixes").join(&install.id),
            _ => self.base_data_dir().join("pfx"),
        }
    }

    /// Caches for one build: the common folder when it shares storage,
    /// otherwise its own folder, split per version for builds whose id does
    /// not already name the version (so an update or `git pull` never runs
    /// on shaders and pipelines translated for different game files).
    pub fn build_cache_dir(&self, install: &crate::library::Install) -> PathBuf {
        match install.isolation {
            crate::library::Isolation::Shared => self.base_cache_dir(),
            _ => {
                let dir = self.base_cache_dir().join("builds").join(&install.id);
                match install.version_key() {
                    Some(v) => dir.join(v),
                    None => dir,
                }
            }
        }
    }

    /// Moves caches written before per-version folders existed (flat in the
    /// build's folder) into the folder of the version it is at now. Cheap
    /// when there is nothing to move: a renames-only pass on one folder.
    pub fn prepare_build_cache(&self, install: &crate::library::Install) {
        if install.isolation == crate::library::Isolation::Shared {
            return;
        }
        let Some(key) = install.version_key() else { return };
        let root = self.base_cache_dir().join("builds").join(&install.id);
        migrate_flat_cache(&root, &key);
    }

    /// A copy of this state as if `id` were the active build (for starting a
    /// second build next to the active one).
    pub fn scoped_to(&self, id: &str) -> Option<State> {
        let install = self.library.installs.iter().find(|i| i.id == id)?.clone();
        let mut st = self.clone();
        st.library.active = Some(install.id.clone());
        st.root = install.path.clone();
        Some(st)
    }

    /// Data directory for the active account (or the default one), shared by
    /// every build that does not use separate storage.
    pub fn base_data_dir(&self) -> PathBuf {
        if let Some(account) = self.active_account() {
            return self.accounts_root.join(&account.slug);
        }
        if self.prefs.portable {
            return util::expand_path(&self.prefs.portable_root).join("data");
        }
        platform::default_data_dir()
    }

    /// The common cache folder; also where the launcher keeps its own files
    /// (save backups, downloads, component work files).
    pub fn base_cache_dir(&self) -> PathBuf {
        if let Some(account) = self.active_account() {
            return self.accounts_root.join(&account.slug).join("cache");
        }
        if self.prefs.portable {
            return util::expand_path(&self.prefs.portable_root).join("cache");
        }
        platform::default_cache_dir()
    }

    pub fn active_account(&self) -> Option<&Account> {
        let name = self.prefs.account.as_ref()?;
        self.accounts.entries.iter().find(|a| &a.slug == name || &a.name == name)
    }

    pub fn larp_exe(&self) -> PathBuf {
        let built = self
            .root
            .join("target")
            .join("x86_64-pc-windows-msvc")
            .join("release")
            .join("larp.exe");
        if built.exists() {
            return built;
        }
        self.root.join("bin").join("larp.exe")
    }

    pub fn run_script(&self) -> PathBuf {
        self.root.join("linux").join("run.sh")
    }

    pub fn setup_script(&self) -> PathBuf {
        self.root.join("linux").join("setup.sh")
    }

    pub fn shader_replace_dir(&self) -> PathBuf {
        let built = self.root.join("target").join("shader-replace");
        if built.exists() {
            return built;
        }
        self.root.join("bin").join("shader-replace")
    }

    pub fn game_exe(&self) -> Option<PathBuf> {
        if !self.prefs.game_exe.trim().is_empty() {
            let path = util::expand_path(&self.prefs.game_exe);
            if path.is_file() {
                return Some(path);
            }
            if path.is_dir()
                && let Some(found) = find_game_in(&path, 2) {
                    return Some(found);
                }
        }
        if let Ok(env) = std::env::var("LARP_GAME_EXE") {
            let path = util::expand_path(&env);
            if path.is_file() {
                return Some(path);
            }
        }
        None
    }

    pub fn autodetect_game(&self) -> Option<PathBuf> {
        let mut roots = Vec::new();
        roots.push(util::home_dir().join("Games"));
        roots.push(util::home_dir().join("games"));
        if let Some(parent) = self.root.parent() {
            roots.push(parent.to_path_buf());
        }
        for root in roots {
            if let Some(found) = find_game_in(&root, 4) {
                return Some(found);
            }
        }
        None
    }

    /// Optional upscalers, generators and compatibility mods shipped beside the
    /// layer (or installed by the player).
    pub fn scaler_status(&self) -> Vec<(String, bool, String)> {
        let bin = self.root.join("bin");
        let data = self.data_dir();
        let mut out = Vec::new();
        let mut add = |name: &str, present: bool, note: &str| {
            out.push((name.to_string(), present, note.to_string()));
        };

        let fsr = bin.join("fsr").join("amd_fidelityfx_loader_dx12.dll").is_file()
            || data.join("fsr").join("amd_fidelityfx_loader_dx12.dll").is_file();
        add("FidelityFX / FSR 4", fsr, "AMD image upscaling and FSR frame generation");

        let dlss = bin.join("dlss").join("nvngx_dlss.dll").is_file()
            || data.join("dlss").join("nvngx_dlss.dll").is_file();
        add("DLSS", dlss, "NVIDIA upscaling (NVIDIA cards only)");

        let ditto = bin.join("dittosr").is_dir();
        add("DittoSR", ditto, "Alternative upscaler with its own dittosr.ini");

        let opti = bin.join("OptiScaler.ini").is_file();
        add("OptiScaler", opti, "Third-party scaler switcher; Insert opens its menu");

        let mfg = bin.join("winmm.dll").is_file() || bin.join("mfg").is_dir();
        add("MFG Unlocker", mfg, "Multi-frame generation proxy; Backspace opens its menu");

        let streamline = bin.join("streamline").join("sl.interposer.dll").is_file();
        add("Streamline", streamline, "NVIDIA frame pacing backend for DLSS generation");

        let sdl = bin.join("SDL3").is_dir() || bin.join("SDL3.dll").is_file();
        add("SDL3 gamepads", sdl, "Lets the layer see DualSense/DualShock pads directly");

        let shaders = self.shader_replace_dir().is_dir();
        add("Shader replacements", shaders, "Shipped by FULL packages; required for RT shadows/reflections");

        out
    }

    pub fn settings_ini(&self) -> Option<PathBuf> {
        // A non-Larp build keeps its own data folder; prefer that settings.ini
        // so the option list and value checks match the build actually run.
        if let Some(install) = self.library.active_install()
            && install.layout != crate::library::Layout::Larp
        {
            let own = self.generic_data_dir(install);
            let mut roots = vec![own.join("data"), own, install.path.join("data"), install.path.clone()];
            if let Some(game) = self.game_exe()
                && let Some(dir) = game.parent()
            {
                roots.push(dir.join("data"));
                roots.push(dir.to_path_buf());
            }
            if let Some(found) = crate::settings::find_settings_ini(&roots) {
                return Some(found);
            }
            return None;
        }
        let data = self.data_dir();
        let mut roots = vec![data.join("data"), data.clone(), self.root.join("data"), self.root.clone()];
        if let Some(install) = self.library.active_install() {
            let own = self.generic_data_dir(install);
            roots.push(own.join("data"));
            roots.push(own);
        }
        if let Some(game) = self.game_exe()
            && let Some(dir) = game.parent() {
            roots.push(dir.join("data"));
            roots.push(dir.to_path_buf());
        }
        crate::settings::find_settings_ini(&roots)
    }

    /// The Proton build to use (Linux only).
    pub fn proton_path(&self) -> Option<PathBuf> {
        if !self.prefs.linux_proton.trim().is_empty() {
            let p = util::expand_path(&self.prefs.linux_proton);
            if p.is_dir() {
                return Some(p);
            }
        }
        let mut candidates: Vec<(PathBuf, String)> = Vec::new();
        let mut scan = |dir: PathBuf| {
            let Ok(entries) = std::fs::read_dir(&dir) else { return };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name.to_lowercase().contains("proton") {
                    candidates.push((path.clone(), name));
                }
            }
        };
        for dir in platform::proton_dirs() {
            scan(dir);
        }
        // GE-Proton first, then CachyOS, then Experimental, newest-looking last.
        candidates.sort_by_key(|(_, name)| {
            let n = name.to_lowercase();
            let rank = if n.contains("proton-ge") || n.contains("ge-proton") {
                3
            } else if n.contains("cachyos") {
                2
            } else if n.contains("experimental") {
                1
            } else {
                0
            };
            let number: u32 = n
                .chars()
                .filter(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            (rank, number)
        });
        candidates.last().map(|(p, _)| p.clone())
    }
}

/// Which build folder the launcher works on: LARP_ROOT, the active library
/// build, a build beside the launcher, or the first build found on this PC
/// (which is then registered in the library and activated).
fn resolve_root(library: &mut crate::library::Library, library_path: &Path) -> PathBuf {
    if let Ok(explicit) = std::env::var("LARP_ROOT") {
        let p = util::expand_path(&explicit);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    if let Some(active) = library.active_install() {
        return active.path.clone();
    }
    let beside = platform::program_root();
    let is_build = |p: &Path| p.join("bin").join("larp.exe").exists() || p.join("linux").join("run.sh").exists();
    if is_build(&beside) {
        let name = beside.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Larp".into());
        if let Some(id) = library.register_local(&beside, &name) {
            if library.active.is_none() {
                library.active = Some(id);
            }
            let _ = library.save(library_path);
        }
        return beside;
    }
    // Any Larp-layout install already known.
    if let Some(found) = library.installs.iter().find(|i| i.layout == crate::library::Layout::Larp) {
        return found.path.clone();
    }
    for dir in crate::library::discover_local(&[]) {
        let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "build".into());
        library.register_local(&dir, &name);
    }
    let first = library.installs.iter().find(|i| i.layout == crate::library::Layout::Larp).map(|i| (i.id.clone(), i.path.clone()));
    let _ = library.save(library_path);
    if let Some((id, path)) = first {
        if library.active.is_none() {
            library.active = Some(id);
            let _ = library.save(library_path);
        }
        return path;
    }
    beside
}

fn find_game_in(root: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 || !root.exists() {
        return None;
    }
    let Ok(entries) = std::fs::read_dir(root) else { return None };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            dirs.push(path);
        } else if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            let lower = name.to_lowercase();
            if lower == "game_scarlett_master.exe" {
                return Some(path);
            }
            if lower.starts_with("game") && lower.ends_with(".exe") && !lower.contains("launcher") {
                return Some(path);
            }
        }
    }
    for dir in dirs {
        if let Some(found) = find_game_in(&dir, depth - 1) {
            return Some(found);
        }
    }
    None
}

/// Moves every entry of `root` that is not a per-version folder (`v-*`) into
/// `root/<key>`. Renames only, within one folder, so it is instant.
pub fn migrate_flat_cache(root: &Path, key: &str) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    let legacy: Vec<_> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with("v-"))
        .collect();
    if legacy.is_empty() {
        return;
    }
    let target = root.join(key);
    if std::fs::create_dir_all(&target).is_err() {
        return;
    }
    for e in legacy {
        let to = target.join(e.file_name());
        if !to.exists() {
            let _ = std::fs::rename(e.path(), to);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_flat_caches_into_the_version_folder_once() {
        let root = std::env::temp_dir().join(format!("llauncher-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("shaders")).unwrap();
        std::fs::write(root.join("shaders/a.bin"), b"x").unwrap();
        std::fs::create_dir_all(root.join("v-old/pipelines")).unwrap();
        migrate_flat_cache(&root, "v-new");
        assert!(root.join("v-new/shaders/a.bin").is_file());
        assert!(!root.join("shaders").exists());
        assert!(root.join("v-old/pipelines").is_dir(), "other versions stay put");
        migrate_flat_cache(&root, "v-new"); // nothing left to move
        assert!(root.join("v-new/shaders/a.bin").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }
}
