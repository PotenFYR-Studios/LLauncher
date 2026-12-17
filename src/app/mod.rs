//! The launcher's state and behaviour, independent of how it is drawn.
//!
//! `App` owns everything: preferences, the parsed config files, background
//! work and the running game. The Slint layer (`crate::ui`) reads it to build
//! the view and calls its methods when the user acts.

pub mod ops;
pub mod options;

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

use crate::core::{
    buildcfg, builds, components, envcfg::EnvFile, hardware::Hardware, launch, library, portwatch,
    procs::{self, Runner, Task},
    saves, settings::Catalog, smart, state, state::State, util,
};


/// Wakes the UI thread when background work has news.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Navigation: the eight pages and their sub-pages.
pub const PAGES: &[(&str, &str, &[(&str, &str)])] = &[
    ("play", "Play", &[]),
    ("smart", "Smart Tune", &[]),
    ("video", "Video", &[("frames", "Frames & upscaling"), ("display", "Display & look"), ("all", "All options"), ("build", "Build options")]),
    ("components", "Components", &[]),
    ("perf", "Performance", &[]),
    ("library", "Library", &[("builds", "Builds"), ("updates", "Updates"), ("portwatch", "PortWatch")]),
    ("toolkit", "Toolkit", &[("doctor", "Doctor"), ("health", "Health & space"), ("studio", "Mods & bundle"), ("sync", "Sync & sources"), ("bench", "Bench & reports")]),
    ("saves", "Saves", &[]),
    ("settings", "Settings", &[("launcher", "Launcher"), ("accounts", "Accounts"), ("storage", "Storage"), ("tools", "Tools")]),
    ("help", "Help", &[]),
];

/// Old tab ids (LARP_LAUNCHER_TAB, saved last tab) mapped to page/sub.
pub fn route(id: &str) -> (String, String) {
    let (page, sub) = match id {
        "smart" => ("smart", ""),
        "frames" => ("video", "frames"),
        "graphics" => ("video", "all"),
        "display" => ("video", "display"),
        "build" => ("video", "build"),
        "components" => ("components", ""),
        "library" => ("library", "builds"),
        "portwatch" => ("library", "portwatch"),
        "updates" => ("library", "updates"),
        "shaders" => ("settings", "tools"),
        "accounts" => ("settings", "accounts"),
        "saves" => ("saves", ""),
        "tools" => ("settings", "launcher"),
        "help" => ("help", ""),
        other => match other.split_once('/') {
            Some((p, s)) if PAGES.iter().any(|(id, ..)| *id == p) => return (p.into(), s.into()),
            _ if PAGES.iter().any(|(id, ..)| *id == other) => (other, ""),
            _ => ("play", ""),
        },
    };
    (page.into(), sub.into())
}

pub fn default_sub(page: &str) -> String {
    PAGES
        .iter()
        .find(|(id, ..)| *id == page)
        .and_then(|(_, _, subs)| subs.first())
        .map(|(id, _)| id.to_string())
        .unwrap_or_default()
}

/// A build started next to the active one (it has separate storage).
pub struct SideGame {
    pub id: String,
    pub name: String,
    pub session: GameSession,
}

pub struct GameSession {
    pub runner: Runner,
    /// Output lines with the moment they arrived, so frame statistics do not
    /// depend on how often the UI loop reads them.
    pub rx: Receiver<(Instant, String)>,
    pub status: Option<String>,
    /// (seconds since start, fps) from larp's frame reports.
    pub fps: Vec<(f32, f32)>,
    /// The last lines of this session's output, for a crash report.
    pub tail: std::collections::VecDeque<String>,
    /// The process ended on its own with a failure (exit code or signal).
    pub failed: Option<String>,
    pub stopped_by_user: bool,
    /// A benchmark run ends itself at this moment.
    pub bench_until: Option<Instant>,
    /// Shell command run after the game exits.
    pub post: String,
    pub post_done: bool,
}

impl GameSession {
    pub fn start(plan: launch::LaunchPlan, waker: Waker) -> Result<Self, String> {
        use std::process::Stdio;
        use std::sync::mpsc::channel;

        let mut command = std::process::Command::new(&plan.program);
        command.args(&plan.args);
        for (key, value) in &plan.envs {
            command.env(key, value);
        }
        if let Some(dir) = &plan.dir {
            command.current_dir(dir);
        }
        command.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
        let mut runner = Runner::spawn(command).map_err(|e| format!("could not start: {e}"))?;

        let (tx, rx) = channel();
        let pipe = |reader: Box<dyn std::io::Read + Send>, tx: std::sync::mpsc::Sender<(Instant, String)>, waker: Waker| {
            std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(reader).lines().map_while(Result::ok) {
                    if tx.send((Instant::now(), procs::strip_ansi(&line))).is_err() {
                        break;
                    }
                    waker();
                }
            });
        };
        if let Some(stdout) = runner.child.stdout.take() {
            pipe(Box::new(stdout), tx.clone(), waker.clone());
        }
        if let Some(stderr) = runner.child.stderr.take() {
            pipe(Box::new(stderr), tx, waker);
        }
        Ok(Self { runner, rx, status: None, fps: Vec::new(), tail: Default::default(), failed: None, stopped_by_user: false, bench_until: None, post: String::new(), post_done: false })
    }

    pub fn poll(&mut self, log: &mut Vec<String>) -> bool {
        while let Ok((at, line)) = self.rx.try_recv() {
            if let Some(f) = crate::core::perf::parse_fps(&line) {
                self.fps.push((at.saturating_duration_since(self.runner.started).as_secs_f32(), f));
            }
            self.tail.push_back(line.clone());
            if self.tail.len() > 200 {
                self.tail.pop_front();
            }
            log.push(line);
            if log.len() > 6000 {
                log.drain(..2000);
            }
        }
        if self.status.is_none()
            && let Some(status) = self.runner.poll() {
                self.status = Some(match status.code() {
                    Some(0) => "The game exited normally.".to_string(),
                    Some(code) => {
                        self.failed = Some(format!("exit code {code}"));
                        format!("The game exited with code {code}.")
                    }
                    None => {
                        self.failed = Some("ended by a signal".into());
                        "The game process ended.".to_string()
                    }
                });
                // Proton's wrapper often exits with 0 even when the game
                // crashed: the log tells.
                if self.failed.is_none()
                    && let Some(line) = crate::core::perf::crash_line(self.tail.iter()) {
                        self.failed = Some(format!("crash in the log: {line}"));
                    }
                if self.stopped_by_user {
                    self.failed = None;
                }
            }
        self.status.is_some()
    }

    pub fn elapsed(&self) -> std::time::Duration {
        self.runner.started.elapsed()
    }
}

#[derive(Clone)]
pub enum ConfirmAction {
    StopGame,
    DeleteAccount(String),
    ClearCache(PathBuf, String),
    RestoreBackup(PathBuf, String),
    InstallRelease { tag: String, asset: String, url: String },
    ApplyPreset(String),
    ResetSettings,
    RunSetup,
    RemoveDesktop(Vec<PathBuf>),
    EnablePortable(String),
    ApplySmart,
    RemoveComponent { id: String, include_package: bool },
    RemoveAllComponents,
    DeleteBackup(PathBuf),
    DeletePaths(Vec<PathBuf>, String),
    RemoveInstall { id: String, delete_files: bool },
    RemoveSource(String),
    BuildInstall(String),
    CleanClone(String),
    UnlinkSaves(PathBuf),
    ShareSaves,
    ShareSaveFolder(PathBuf),
    UnlinkAllSaves,
    RestoreSaveBackup(PathBuf, String),
    DeleteSaveBackup(PathBuf),
    ImportSaves(PathBuf),
    SetIsolation(String, crate::core::library::Isolation),
    CopySavesInto(String),
    RemoveInstallWithData(String),
    QuitAndStop,
    ImportProfile,
    IsolateAndStart(String),
    ClearBuildCaches(String, Vec<PathBuf>),
    DeleteBuildLeftover(PathBuf),
    WipeSaves(PathBuf),
    PruneSaveBackups,
    InstallAllComponents,
    ExportProfile,
    ClearProfile,
}

impl ConfirmAction {
    pub fn danger(&self) -> bool {
        matches!(
            self,
            ConfirmAction::StopGame
                | ConfirmAction::DeleteAccount(_)
                | ConfirmAction::ClearCache(..)
                | ConfirmAction::RemoveComponent { .. }
                | ConfirmAction::RemoveAllComponents
                | ConfirmAction::DeleteBackup(_)
                | ConfirmAction::DeletePaths(..)
                | ConfirmAction::RemoveInstall { .. }
                | ConfirmAction::RemoveInstallWithData(_)
                | ConfirmAction::WipeSaves(_)
                | ConfirmAction::ClearBuildCaches(..)
                | ConfirmAction::DeleteBuildLeftover(_)
                | ConfirmAction::PruneSaveBackups
                | ConfirmAction::RemoveSource(_)
                | ConfirmAction::CleanClone(_)
                | ConfirmAction::ImportSaves(_)
                | ConfirmAction::RestoreSaveBackup(..)
                | ConfirmAction::ResetSettings
                | ConfirmAction::ClearProfile
        )
    }
}

pub struct Confirm {
    pub title: String,
    pub message: String,
    pub yes: String,
    pub action: ConfirmAction,
}

/// Follow-up work for when the current background task finishes.
/// Which cleanup a worker ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanKind {
    /// The daily cleanup of builds unplayed for N days.
    Daily { forced: bool },
    /// Smart cleanup to keep the minimum free space.
    Smart { forced: bool },
}

#[derive(Clone)]
pub enum AfterTask {
    RegisterInstall(library::Install),
    RefreshInstall(String),
    BuildFinished(String),
    /// The portable Windows cross-build tools finished downloading.
    CrossTools(String),
    /// The MSVC/Windows SDK cross tools finished downloading.
    XwinTools(String),
    RemoveInstall(String),
    Components,
    Installed,
    Environment,
    /// Setup of a build's own prefix finished: start it (None = the active build).
    StartAfterSetup(Option<String>),
}

/// What a file dialog was opened for.
#[derive(Clone, Debug)]
pub enum Pick {
    GameExe,
    ComponentFile(String),
    LibraryFolder,
    LibraryDir,
    DesktopIcon,
    SavesExport,
    SavesImport,
    ProfileExport,
    ProfileImport,
    BackupCopyDir,
    PerfExport,
    BundleExport,
    BundleImport,
    ModPath(String),
    SaveSyncDir,
}

/// Requests for the window, carried out by the UI layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCmd {
    Hide,
    Show,
    Quit,
}

/// Cheap facts shown every frame, refreshed every few seconds instead of
/// being read from disk on every frame.
pub struct Facts {
    pub at: Option<Instant>,
    pub checks: Vec<launch::Check>,
    pub build: Option<builds::BuildInfo>,
    pub backups: Vec<(String, PathBuf, u64)>,
    pub downloads: Vec<(String, PathBuf, u64)>,
}

impl Facts {
    fn empty() -> Self {
        Self { at: None, checks: Vec::new(), build: None, backups: Vec::new(), downloads: Vec::new() }
    }
}

/// Folder sizes computed on a worker thread; the UI never waits on a disk walk.
pub struct SizeCache {
    map: std::collections::HashMap<PathBuf, (u64, Instant)>,
    pending: std::collections::HashSet<PathBuf>,
    tx: std::sync::mpsc::Sender<PathBuf>,
    rx: Receiver<(PathBuf, u64)>,
}

impl SizeCache {
    fn new(waker: Waker) -> Self {
        let (tx, work_rx) = std::sync::mpsc::channel::<PathBuf>();
        let (done_tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(path) = work_rx.recv() {
                let bytes = util::dir_size(&path, 10);
                if done_tx.send((path, bytes)).is_err() {
                    break;
                }
                waker();
            }
        });
        Self { map: Default::default(), pending: Default::default(), tx, rx }
    }

    /// Last known size (None until the first walk finishes); refreshes after 30 s.
    pub fn get(&mut self, path: &std::path::Path) -> Option<u64> {
        while let Ok((p, bytes)) = self.rx.try_recv() {
            self.pending.remove(&p);
            self.map.insert(p, (bytes, Instant::now()));
        }
        let known = self.map.get(path).copied();
        let stale = known.map(|(_, at)| at.elapsed().as_secs() >= 30).unwrap_or(true);
        if stale && !self.pending.contains(path) {
            self.pending.insert(path.to_path_buf());
            let _ = self.tx.send(path.to_path_buf());
        }
        known.map(|(b, _)| b)
    }

    pub fn invalidate(&mut self) {
        self.map.clear();
    }
}

/// Toast tone: 1 good, 2 warning, 3 error, 5 info.
pub struct Toast {
    pub text: String,
    pub at: Instant,
    pub tone: i32,
}

pub struct App {
    pub st: State,
    pub env: EnvFile,
    pub catalog: Catalog,
    pub hw: Hardware,
    pub page: String,
    pub sub: String,
    pub toast: Option<Toast>,
    pub confirm: Option<Confirm>,
    pub error: Option<(String, String)>,
    pub task: Option<Task>,
    pub after_task: Option<AfterTask>,
    pub game: Option<GameSession>,
    pub game_log: Vec<String>,
    /// Crash doctor input from the last finished session.
    pub last_failure: Option<String>,
    pub last_tail: Vec<String>,
    pub log_query: String,
    pub side_games: Vec<SideGame>,
    pub autostart: bool,
    pub waker: Waker,
    pub window_cmds: Vec<WindowCmd>,
    pub auto_hidden: bool,

    pub options_query: String,
    pub options_section: String,
    pub build_query: String,
    pub help_query: String,
    pub custom_var: String,
    pub custom_value: String,

    pub releases: Vec<builds::Release>,
    pub releases_rx: Option<Receiver<Result<Vec<builds::Release>, String>>>,
    pub updates_error: Option<String>,
    pub updates_all_flavors: bool,
    pub pending_update_check: bool,
    pub open_releases: std::collections::HashSet<String>,

    pub desktop_icon: String,
    pub settings_backup_done: bool,
    pub resolved_env: Option<String>,
    pub last_launch: Option<String>,
    pub shader_jobs: u32,
    pub sizes: SizeCache,
    pub facts: Facts,

    pub comp_status: Vec<components::Status>,
    pub comp_rx: Option<Receiver<Vec<components::Status>>>,
    pub comp_found: Vec<components::Found>,
    pub scan_rx: Option<Receiver<Vec<components::Found>>>,
    pub scan_progress: Arc<std::sync::atomic::AtomicUsize>,
    pub scan_done: bool,

    pub exe_verify: Option<Result<bool, String>>,
    pub verify_rx: Option<Receiver<Result<bool, String>>>,
    pub smart_goal: smart::Goal,

    pub portwatch: portwatch::Feed,
    pub portwatch_rx: Option<Receiver<Result<portwatch::Feed, String>>>,
    pub portwatch_error: Option<String>,
    pub portwatch_next: u64,
    pub portwatch_cooldown: u64,
    /// A cache cleanup running on a worker: (bytes freed, what was cleaned, kind).
    pub clean_rx: Option<std::sync::mpsc::Receiver<(u64, Vec<String>, CleanKind)>>,
    /// When smart cleanup last checked the free space.
    pub smart_clean_at: Option<Instant>,
    /// The window is hidden or minimized: background work slows down.
    pub window_hidden: bool,
    pub portwatch_query: String,
    pub portwatch_gpu: String,
    pub portwatch_tier: String,
    pub portwatch_sort: String,
    pub portwatch_view: String,
    pub portwatch_expanded: Option<String>,
    pub show_unavailable: bool,

    pub source_releases: std::collections::HashMap<String, Result<Vec<builds::Release>, String>>,
    pub source_rx: Vec<(String, Receiver<Result<Vec<builds::Release>, String>>)>,
    pub selected_source: Option<String>,
    /// Sources whose newest release should be installed once fetched (PortWatch "Install").
    pub pending_installs: std::collections::HashSet<String>,
    /// Clone installs that should be built automatically once cloned (PortWatch Install/From source).
    pub pending_builds: std::collections::HashSet<String>,
    /// Sources that already used their one automatic fallback (source↔release).
    pub fallback_used: std::collections::HashSet<String>,
    /// Installs that already tried a Windows cross-build (MinGW stage).
    pub cross_tried: std::collections::HashSet<String>,
    /// Installs that already tried the MSVC/Windows SDK cross-build stage.
    pub cross_msvc_tried: std::collections::HashSet<String>,
    /// Make this install active when it finishes.
    pub activate_next: Option<String>,
    /// Sources being updated from a library build → was that build active.
    pub updating: std::collections::HashMap<String, bool>,
    pub library_checked: Option<Instant>,
    /// Games found running that this launcher did not start (or no longer
    /// tracks, e.g. after a restart): install id → processes.
    pub external_games: Vec<(String, Vec<crate::core::procs::GameProc>)>,
    pub external_at: Option<Instant>,
    /// Process groups asked to stop: forced after 10 seconds.
    pub kill_queue: Vec<(u32, Instant)>,
    /// Single processes (games started elsewhere) asked to stop: forced after 10 s.
    pub kill_pids: Vec<(u32, Instant)>,
    /// GitHub refused requests (hourly limit): pause background checks.
    pub github_backoff: Option<Instant>,
    pub disk_at: Option<Instant>,
    pub disk_warned: bool,
    pub notified: std::collections::HashSet<String>,
    /// A profile file waiting for the user's confirmation.
    pub profile_import: Option<std::collections::BTreeMap<String, String>>,
    /// After this build is deleted, also remove its own data folder.
    pub delete_data_after: Option<(String, PathBuf)>,
    pub new_source: String,
    pub new_source_name: String,
    pub expanded_install: Option<String>,
    pub git_summaries: std::collections::HashMap<PathBuf, String>,

    pub caps: buildcfg::Caps,
    pub caps_rx: Option<Receiver<buildcfg::Caps>>,
    pub save_info: saves::Info,
    pub saves_at: Option<Instant>,
    pub saves_export: String,
    pub saves_import: String,
    pub accounts_new_name: String,
    pub accounts_new_note: String,

    pub catalog_stamp: Option<(u64, u64)>,
    pub env_stamp: Option<(u64, u64)>,
    pub reload_at: Option<Instant>,

    pub tray: Option<crate::core::tray::Tray>,
    pub tray_retry_at: u64,
    pub tray_warned: bool,
    pub tray_minimize: Option<bool>,
    pub tray_running: Option<bool>,

    pub pick_rx: Option<Receiver<(Pick, Option<PathBuf>)>>,
}

impl App {
    pub fn new(autostart: bool, waker: Waker) -> Self {
        let mut st = State::load();
        builds::set_token(&st.prefs.github_token);
        let env = EnvFile::load(&st.linux_env);

        // First run: take the game path from the config file or find it.
        if st.prefs.game_exe.trim().is_empty() {
            if let Some(value) = env.get("LARP_GAME_EXE").map(str::to_string) {
                st.prefs.game_exe = value;
            }
            if st.game_exe().is_none()
                && let Some(found) = st.autodetect_game() {
                    st.prefs.game_exe = found.display().to_string();
                }
        }
        // Always keep the executable itself, even if the config names a folder.
        if let Some(found) = st.game_exe() {
            st.prefs.game_exe = found.display().to_string();
        }

        // Older versions wrote their values into a managed block at the end of
        // linux.env. Those values become the launcher profile once; the file
        // itself is left exactly as it is.
        let mut migrated = 0;
        if !st.prefs.migrated_managed_block {
            st.prefs.migrated_managed_block = true;
            for (k, v) in env.managed.clone() {
                if let std::collections::btree_map::Entry::Vacant(e) = st.prefs.overrides.entry(k) {
                    e.insert(v);
                    migrated += 1;
                }
            }
        }
        st.save_prefs();

        let catalog = st.settings_ini().map(|p| Catalog::load(&p)).unwrap_or_default();
        let hw = Hardware::probe();
        let wanted = std::env::var("LARP_LAUNCHER_TAB").unwrap_or_else(|_| st.prefs.last_tab.clone());
        let (page, mut sub) = route(&wanted);
        if sub.is_empty() {
            sub = default_sub(&page);
        }
        let threads = hw.threads.max(1);
        let icon = if st.prefs.icon_png.trim().is_empty() {
            crate::default_icon_path(&st)
        } else {
            PathBuf::from(&st.prefs.icon_png)
        };
        let catalog_stamp = file_stamp(st.settings_ini());
        let env_stamp = file_stamp(Some(st.linux_env.clone()));
        let portwatch = portwatch::load_cache(&st.config_dir).unwrap_or_default();
        let portwatch_next = if st.prefs.portwatch_last == 0 {
            util::now_secs()
        } else {
            st.prefs.portwatch_last + st.prefs.portwatch_interval_min.clamp(5, 1_440) * 60
        };
        let options_section = if !st.prefs.options_section.is_empty()
            && catalog.options.iter().any(|o| o.section == st.prefs.options_section)
        {
            st.prefs.options_section.clone()
        } else {
            catalog.options.first().map(|o| o.section.clone()).unwrap_or_else(|| "picture".into())
        };
        let saves_export = format!("~/{}", saves::export_name());
        let all_flavors = st.prefs.all_flavors;
        let shader_jobs = if st.prefs.shader_jobs == 0 { threads } else { st.prefs.shader_jobs.clamp(1, 64) };
        let pw_query = st.prefs.pw_query.clone();
        let pw_gpu = st.prefs.pw_gpu.clone();
        let pw_tier = st.prefs.pw_tier.clone();
        let pw_sort = st.prefs.pw_sort.clone();
        let pw_unavailable = st.prefs.pw_unavailable;

        let mut app = Self {
            st,
            env,
            catalog,
            hw,
            page,
            sub,
            toast: None,
            confirm: None,
            error: None,
            task: None,
            after_task: None,
            game: None,
            game_log: Vec::new(),
            last_failure: None,
            last_tail: Vec::new(),
            log_query: String::new(),
            side_games: Vec::new(),
            autostart,
            sizes: SizeCache::new(waker.clone()),
            waker,
            window_cmds: Vec::new(),
            auto_hidden: false,
            options_query: String::new(),
            options_section,
            build_query: String::new(),
            help_query: String::new(),
            custom_var: String::new(),
            custom_value: String::new(),
            releases: Vec::new(),
            releases_rx: None,
            updates_error: None,
            updates_all_flavors: all_flavors,
            pending_update_check: std::env::var("LARP_LAUNCHER_CHECK").is_ok(),
            open_releases: Default::default(),
            desktop_icon: icon.display().to_string(),
            settings_backup_done: false,
            resolved_env: None,
            last_launch: None,
            shader_jobs,
            facts: Facts::empty(),
            comp_status: Vec::new(),
            comp_rx: None,
            comp_found: Vec::new(),
            scan_rx: None,
            scan_progress: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            scan_done: false,
            exe_verify: None,
            verify_rx: None,
            smart_goal: smart::Goal::Balanced,
            portwatch,
            portwatch_rx: None,
            portwatch_error: None,
            portwatch_next,
            portwatch_cooldown: 0,
            clean_rx: None,
            smart_clean_at: None,
            window_hidden: false,
            portwatch_query: pw_query,
            portwatch_gpu: pw_gpu,
            portwatch_tier: pw_tier,
            portwatch_sort: pw_sort,
            portwatch_view: "projects".into(),
            portwatch_expanded: None,
            show_unavailable: pw_unavailable,
            source_releases: Default::default(),
            source_rx: Vec::new(),
            selected_source: None,
            pending_installs: Default::default(),
            pending_builds: Default::default(),
            fallback_used: Default::default(),
            cross_tried: Default::default(),
            cross_msvc_tried: Default::default(),
            activate_next: None,
            updating: Default::default(),
            library_checked: None,
            external_games: Vec::new(),
            external_at: None,
            kill_queue: Vec::new(),
            kill_pids: Vec::new(),
            github_backoff: None,
            disk_at: None,
            disk_warned: false,
            notified: Default::default(),
            profile_import: None,
            delete_data_after: None,
            new_source: String::new(),
            new_source_name: String::new(),
            expanded_install: None,
            git_summaries: Default::default(),
            caps: buildcfg::Caps::default(),
            caps_rx: None,
            save_info: saves::Info::default(),
            saves_at: None,
            saves_export,
            saves_import: String::new(),
            accounts_new_name: String::new(),
            accounts_new_note: String::new(),
            catalog_stamp,
            env_stamp,
            reload_at: None,
            tray: None,
            tray_retry_at: 0,
            tray_warned: false,
            tray_minimize: None,
            tray_running: None,
            pick_rx: None,
        };
        app.smart_goal = smart::Goal::from_id(&app.st.prefs.smart_goal);
        app.sync_library_versions();
        app.refresh_components();
        app.verify_exe();
        app.rescan_caps();
        if app.st.prefs.auto_check_updates {
            app.pending_update_check = true;
        }
        app.refresh_facts(true);
        app.refresh_saves(true);
        app.sync_tray();
        app.remove_stale_shortcuts();
        if migrated > 0 {
            app.toast_tone(
                format!("{migrated} value(s) the old launcher kept in linux.env are now launcher settings (Settings → Launcher). linux.env was not changed."),
                5,
            );
        }
        app
    }

    pub fn navigate(&mut self, page: &str, sub: &str) {
        if !PAGES.iter().any(|(id, ..)| *id == page) {
            return;
        }
        self.page = page.to_string();
        self.sub = if sub.is_empty() || !PAGES.iter().any(|(id, _, subs)| *id == page && subs.iter().any(|(s, _)| *s == sub)) {
            default_sub(page)
        } else {
            sub.to_string()
        };
        let id = if self.sub.is_empty() { self.page.clone() } else { format!("{}/{}", self.page, self.sub) };
        if self.st.prefs.last_tab != id {
            self.st.prefs.last_tab = id;
            self.st.save_prefs();
        }
        // Library pages that need data fetch it when first opened.
        if self.page == "library" && self.sub == "updates" && self.releases.is_empty() && self.releases_rx.is_none() {
            self.check_updates();
        }
    }

    /// The library's record of the active Larp build can go stale after an
    /// in-place update; BUILD.txt is the truth.
    pub fn sync_library_versions(&mut self) {
        let mut changed = false;
        for install in &mut self.st.library.installs {
            if install.layout == library::Layout::Larp
                && let Some(info) = builds::build_info(&install.path)
                    && !info.tag.is_empty() && info.tag != install.version {
                        install.version = info.tag;
                        changed = true;
                    }
        }
        if changed {
            self.st.save_library();
        }
        for install in &self.st.library.installs {
            self.st.prepare_build_cache(install);
        }
    }

    /// Re-read what the active build supports (worker thread).
    pub fn rescan_caps(&mut self) {
        let (root, layout, name) = match self.st.library.active_install() {
            Some(i) => (i.path.clone(), Some(i.layout.clone()), i.name.clone()),
            None => (
                self.st.root.clone(),
                None,
                self.st.root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            ),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(buildcfg::scan(&root, layout, &name));
            waker();
        });
        self.caps_rx = Some(rx);
    }

    pub fn is_larp(&self) -> bool {
        if let Some(install) = self.st.library.active_install() {
            return install.layout == library::Layout::Larp;
        }
        self.caps.layout.as_ref().map(|l| *l == library::Layout::Larp).unwrap_or(true)
    }

    /// Does the active build use this page?
    pub fn page_available(&self, page: &str, sub: &str) -> bool {
        let video = self.is_larp()
            || self.caps.schema.is_some()
            || (self.caps.scanned
                && ["LARP_UPSCALER", "LARP_FRAME_GENERATION", "LARP_FRAME_RATE", "LARP_DISPLAY_MODE", "LARP_HDR"]
                    .iter()
                    .any(|k| self.caps.supports(k)));
        match (page, sub) {
            ("video", "build") => self.caps.schema.is_some(),
            ("video", _) => video,
            ("smart", _) | ("library", "updates") => self.is_larp(),
            ("settings", "tools") => true,
            _ => true,
        }
    }

    pub fn refresh_components(&mut self) {
        let root = self.st.root.clone();
        let data = self.st.data_dir();
        let manifest = components::Manifest::load(&self.st.manifest_path());
        let (tx, rx) = std::sync::mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(components::status(&root, &data, &manifest));
            waker();
        });
        self.comp_rx = Some(rx);
    }

    pub fn component(&self, id: &str) -> Option<&components::Status> {
        self.comp_status.iter().find(|s| s.id == id)
    }

    pub fn has_component(&self, id: &str) -> bool {
        self.component(id).map(|s| s.present).unwrap_or(false)
    }

    /// Hash larp.exe against BUILD.txt on a worker thread.
    pub fn verify_exe(&mut self) {
        let exe = self.st.larp_exe();
        let expected = builds::build_info(&self.st.root).map(|b| b.sha256).unwrap_or_default();
        if expected.is_empty() || !exe.is_file() {
            self.exe_verify = None;
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = util::sha256_file(&exe).map(|h| h.eq_ignore_ascii_case(&expected)).map_err(|e| e.to_string());
            let _ = tx.send(result);
            waker();
        });
        self.verify_rx = Some(rx);
        self.exe_verify = None;
    }

    pub fn refresh_facts(&mut self, force: bool) {
        let every = if self.background() { 30.0 } else { 3.0 };
        let stale = self.facts.at.map(|t| t.elapsed().as_secs_f32() > every).unwrap_or(true);
        if !force && !stale {
            return;
        }
        self.facts = Facts {
            at: Some(Instant::now()),
            checks: launch::preflight(&self.st, &self.env),
            build: builds::build_info(&self.st.root),
            backups: builds::list_backups(&self.st.base_cache_dir()),
            downloads: builds::list_downloads(&self.st.base_cache_dir()),
        };
    }

    /// Re-read the save locations, backups and counts. Cheap: no folder walk.
    pub fn refresh_saves(&mut self, force: bool) {
        let every = if self.background() { 30.0 } else { 3.0 };
        let stale = self.saves_at.map(|t| t.elapsed().as_secs_f32() > every).unwrap_or(true);
        if !force && !stale {
            return;
        }
        self.save_info = saves::info(&self.st);
        self.saves_at = Some(Instant::now());
    }

    /// Keep the tray icon in step with the preferences and the game state.
    pub fn sync_tray(&mut self) {
        if !self.st.prefs.tray_enabled {
            if self.tray.is_some() {
                self.tray = None;
                self.tray_minimize = None;
                self.tray_running = None;
            }
            return;
        }
        if self.tray.is_none() {
            let now = util::now_secs();
            if now < self.tray_retry_at {
                return;
            }
            match crate::core::tray::Tray::start(self.waker.clone(), crate::LOGO_256, self.st.prefs.minimize_to_tray, self.game.is_some()) {
                Ok(tray) => {
                    self.tray = Some(tray);
                    self.tray_minimize = Some(self.st.prefs.minimize_to_tray);
                    self.tray_running = Some(self.game.is_some());
                }
                Err(err) => {
                    self.tray_retry_at = now + 60;
                    log::warn!("tray icon unavailable: {err}");
                    if !self.tray_warned {
                        self.tray_warned = true;
                        self.toast_tone(format!("Tray icon unavailable: {err}"), 2);
                    }
                }
            }
        }
        if let Some(tray) = &mut self.tray {
            if self.tray_minimize != Some(self.st.prefs.minimize_to_tray) {
                tray.set_minimize(self.st.prefs.minimize_to_tray);
                self.tray_minimize = Some(self.st.prefs.minimize_to_tray);
            }
            let running = self.game.is_some();
            if self.tray_running != Some(running) {
                tray.set_game_running(running);
                self.tray_running = Some(running);
            }
        }
    }

    /// Apply whatever the user picked in the tray menu.
    pub fn handle_tray(&mut self) {
        use crate::core::tray::TrayAction;
        let actions = self.tray.as_mut().map(|tray| tray.poll()).unwrap_or_default();
        for action in actions {
            match action {
                TrayAction::Show => self.show_window(),
                TrayAction::Hide => self.hide_window(),
                TrayAction::Play => {
                    if self.st.game_exe().is_none() {
                        self.show_window();
                    }
                    self.start_game();
                }
                TrayAction::Stop => self.stop_game(),
                TrayAction::ToggleMinimize => {
                    self.st.prefs.minimize_to_tray = !self.st.prefs.minimize_to_tray;
                    self.st.save_prefs();
                    self.tray_minimize = None;
                    if !self.st.prefs.minimize_to_tray && self.auto_hidden && self.game.is_none() {
                        self.show_window();
                    }
                }
                TrayAction::Quit => self.quit(),
            }
        }
    }

    pub fn hide_window(&mut self) {
        self.auto_hidden = true;
        self.window_cmds.push(WindowCmd::Hide);
    }

    pub fn show_window(&mut self) {
        self.auto_hidden = false;
        self.window_cmds.push(WindowCmd::Show);
    }

    /// Stop everything that runs and close the launcher.
    pub fn quit(&mut self) {
        self.st.save_prefs();
        if let Some(game) = &mut self.game {
            game.runner.stop();
        }
        for side in &mut self.side_games {
            side.session.runner.stop();
        }
        if let Some(task) = &self.task {
            task.request_cancel();
        }
        self.window_cmds.push(WindowCmd::Quit);
    }

    /// Keep a failed action on screen with the full message.
    pub fn report_error(&mut self, title: impl Into<String>, message: impl Into<String>) {
        let title = title.into();
        let message = message.into();
        log::error!("{title}: {message}");
        self.error = Some((title.clone(), message));
        self.toast_tone(format!("{title}. See details."), 3);
    }

    /// A short message in the corner. The tone is guessed from the wording.
    pub fn toast(&mut self, message: impl Into<String>) {
        let message = message.into();
        let lower = message.to_lowercase();
        let tone = if ["could not", "failed", "error", "not found", "mismatch", "refused", "cannot"].iter().any(|w| lower.contains(w)) {
            3
        } else if lower.contains("warning") || lower.contains("already") || lower.contains("modified") {
            2
        } else {
            1
        };
        self.toast_tone(message, tone);
    }

    pub fn toast_tone(&mut self, message: impl Into<String>, tone: i32) {
        self.toast = Some(Toast { text: message.into(), at: Instant::now(), tone });
    }

    pub fn ask(&mut self, title: impl Into<String>, message: impl Into<String>, yes: impl Into<String>, action: ConfirmAction) {
        self.confirm = Some(Confirm { title: title.into(), message: message.into(), yes: yes.into(), action });
    }

    pub fn refresh_catalog(&mut self) {
        let path = self.st.settings_ini();
        match &path {
            Some(path) => self.catalog = Catalog::load(path),
            None => self.catalog = Catalog::default(),
        }
        self.catalog_stamp = file_stamp(path);
    }

    pub fn reload_env(&mut self) {
        self.env = EnvFile::load(&self.st.linux_env);
        self.env_stamp = file_stamp(Some(self.st.linux_env.clone()));
    }

    /// Pick up settings.ini or linux.env changes made outside the launcher:
    /// the in-game F10 menu writes settings.ini, and people edit linux.env by
    /// hand. Runs at most once a second and never while a task is writing.
    fn reload_files_if_changed(&mut self) {
        if self.task_running() {
            return;
        }
        let settings = self.st.settings_ini();
        let stamp = file_stamp(settings.clone());
        if stamp != self.catalog_stamp {
            match (&settings, &stamp) {
                (Some(path), Some(_)) => self.catalog = Catalog::load(path),
                (_, None) => self.catalog = Catalog::default(),
                _ => {}
            }
            self.catalog_stamp = stamp;
            self.facts.at = None;
            if !self.catalog.options.iter().any(|o| o.section == self.options_section) {
                self.options_section = self.catalog.options.first().map(|o| o.section.clone()).unwrap_or_else(|| "picture".into());
            }
        }
        let stamp = file_stamp(Some(self.st.linux_env.clone()));
        if stamp != self.env_stamp {
            self.env = EnvFile::load(&self.st.linux_env);
            self.env_stamp = stamp;
        }
    }

    pub fn task_running(&self) -> bool {
        self.task.as_ref().map(|t| !t.done).unwrap_or(false)
    }

    /// A game started from the launcher is running: network checks, disk
    /// scans and cleanups wait, so they never compete with the game.
    pub fn gaming(&self) -> bool {
        self.game.is_some() || !self.side_games.is_empty()
    }

    /// Nobody is looking at the launcher, or a game has the machine.
    pub fn background(&self) -> bool {
        self.window_hidden || self.gaming()
    }

    /// Something visible is changing (a task, a game, a download), so the
    /// page refreshes more often.
    pub fn lively(&self) -> bool {
        self.task_running() || self.gaming() || self.clean_rx.is_some() || !self.source_rx.is_empty()
    }

    /// Start background work unless something else is already running.
    pub fn spawn_task(&mut self, task: Task, after: Option<AfterTask>) -> bool {
        if self.task_running() {
            self.toast_tone("Another task is still running; wait for it or cancel it in the status bar.", 2);
            return false;
        }
        self.after_task = after;
        self.task = Some(task);
        self.st.prefs.show_log = true;
        true
    }

    /// The lines the log drawer shows: the running task's, else the game's.
    pub fn current_log(&self) -> &[String] {
        if let Some(task) = &self.task
            && !task.logs.is_empty() {
                return &task.logs;
            }
        &self.game_log
    }

    /// Everything that happens in the background, checked a few times a second.
    pub fn poll(&mut self) {
        let reload_every = if self.background() { 5.0 } else { 1.0 };
        if self.reload_at.map(|t| t.elapsed().as_secs_f32() >= reload_every).unwrap_or(true) {
            self.reload_at = Some(Instant::now());
            self.reload_files_if_changed();
        }
        self.refresh_facts(false);
        self.refresh_saves(false);
        self.handle_tray();
        self.sync_tray();

        if self.autostart {
            self.autostart = false;
            if self.game.is_none() {
                self.start_game();
            }
        }
        if self.pending_update_check {
            self.pending_update_check = false;
            self.check_updates();
        }

        if let Some(rx) = &self.comp_rx {
            match rx.try_recv() {
                Ok(status) => {
                    self.comp_status = status;
                    self.comp_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.comp_rx = None,
                Err(_) => {}
            }
        }
        if let Some(rx) = &self.caps_rx {
            match rx.try_recv() {
                Ok(caps) => {
                    self.caps = caps;
                    self.caps_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.caps_rx = None,
                Err(_) => {}
            }
        }
        if let Some(rx) = &self.verify_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.exe_verify = Some(result);
                    self.verify_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.verify_rx = None,
                Err(_) => {}
            }
        }
        if let Some(rx) = &self.scan_rx {
            match rx.try_recv() {
                Ok(found) => {
                    let n = found.len();
                    self.comp_found = found;
                    self.scan_rx = None;
                    self.scan_done = true;
                    self.toast(format!("Scan finished: {n} usable copies found on this PC."));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.scan_rx = None,
                Err(_) => {}
            }
        }
        if let Some(rx) = &self.pick_rx {
            match rx.try_recv() {
                Ok((pick, path)) => {
                    self.pick_rx = None;
                    if let Some(path) = path {
                        self.picked(pick, path);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.pick_rx = None,
                Err(_) => {}
            }
        }
        self.poll_clean();
        self.poll_portwatch();
        // Background housekeeping: library update checks every 6 hours and
        // the (opt-in) daily cache cleanup.
        if self.github_backoff.map(|t| t.elapsed().as_secs() > 3600).unwrap_or(false) {
            self.github_backoff = None;
        }
        if self.st.prefs.auto_check_updates
            && !self.task_running()
            && !self.gaming()
            && self.github_backoff.is_none()
            && self.library_checked.map(|t| t.elapsed().as_secs() > 6 * 3600).unwrap_or(true)
        {
            self.check_library_updates();
        }
        self.housekeeping();
        if !self.task_running() && !self.gaming() && self.clean_rx.is_none() {
            if self.st.prefs.auto_clean_days > 0 {
                self.auto_clean(false);
            }
            if self.clean_rx.is_none() && self.st.prefs.min_free_gb > 0 && self.smart_clean_at.map(|t| t.elapsed().as_secs() >= 600).unwrap_or(true) {
                self.smart_clean(false);
            }
        }
        let mut finished = Vec::new();
        for (i, (id, rx)) in self.source_rx.iter().enumerate() {
            match rx.try_recv() {
                Ok(result) => finished.push((i, id.clone(), Some(result))),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => finished.push((i, id.clone(), None)),
                Err(_) => {}
            }
        }
        let mut install_now = Vec::new();
        for (i, id, result) in finished.into_iter().rev() {
            self.source_rx.remove(i);
            if let Some(Err(e)) = &result
                && (e.contains("hourly limit") || e.contains("rate limit"))
                && self.github_backoff.is_none()
            {
                self.github_backoff = Some(Instant::now());
                self.toast_tone(
                    "GitHub's hourly limit for anonymous requests is used up; background checks pause for an hour. A GitHub token (Settings → Launcher) raises the limit to 5,000.",
                    2,
                );
            }
            if let Some(r) = result {
                self.source_releases.insert(id.clone(), r);
                if let Some(Ok(releases)) = self.source_releases.get(&id)
                    && self.st.library.source(&id).map(|s| s.auto_download).unwrap_or(false)
                    && !self.task_running()
                {
                    let newest = releases
                        .iter()
                        .filter(|r| !r.draft && self.source_channel_ok(&id, r))
                        .find_map(|r| self.best_asset(r, None).map(|_| r.tag_name.clone()));
                    if let Some(tag) = newest {
                        let install_id = format!("{}-{}", id, library::slug(&tag));
                        let have = self.st.library.installs.iter().any(|i| i.id == install_id);
                        if !have && !self.pending_installs.contains(&id) && !install_now.contains(&id) {
                            self.updating.insert(id.clone(), false);
                            install_now.push(id.clone());
                        }
                    }
                }
            }
            if self.pending_installs.remove(&id) && !install_now.contains(&id) {
                install_now.push(id);
            }
        }
        for id in install_now {
            self.install_latest(&id);
        }
        let offers: Vec<(String, String)> = self
            .st
            .library
            .installs
            .iter()
            .filter_map(|i| self.library_update(i).map(|t| (i.name.clone(), t)))
            .collect();
        for (name, tag) in offers {
            self.notify_once(&format!("update:{name}:{tag}"), "Build update available", &format!("{name}: {tag} is out. Library → Builds → Update."));
        }
        if let Some(rx) = &self.releases_rx {
            match rx.try_recv() {
                Ok(Ok(releases)) => {
                    self.releases = releases;
                    self.updates_error = None;
                    self.releases_rx = None;
                    if let Some(update) = self.update_offer() {
                        self.toast_tone(format!("Update available: {}", update.0), 5);
                    }
                }
                Ok(Err(err)) => {
                    self.updates_error = Some(err);
                    self.releases_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.updates_error = Some("the release check stopped unexpectedly".into());
                    self.releases_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        self.poll_task();
        let finished = if let Some(game) = &mut self.game {
            if game.poll(&mut self.game_log) {
                Some((
                    game.status.clone().unwrap_or_default(),
                    game.failed.clone(),
                    game.tail.iter().cloned().collect::<Vec<_>>(),
                    game.post.clone(),
                    game.post_done,
                ))
            } else {
                None
            }
        } else {
            None
        };
        if let Some((status, failure, tail, post, post_done)) = finished {
            let id = self.st.library.active.clone().unwrap_or_default();
            if !post.is_empty() && !post_done {
                self.run_hook_script(&id, &post);
            }
            if let Some(mut session) = self.game.take() {
                session.post_done = true;
                self.finish_session(&id, session);
            }
            self.last_failure = failure;
            self.last_tail = tail;
            self.toast_tone(status, 5);
            if self.auto_hidden && self.side_games.is_empty() {
                self.show_window();
            }
        }
        let mut ended = Vec::new();
        for (i, side) in self.side_games.iter_mut().enumerate() {
            let mut lines = Vec::new();
            let done = side.session.poll(&mut lines);
            self.game_log.extend(lines.into_iter().map(|l| format!("[{}] {l}", side.name)));
            if done {
                ended.push((i, format!("{}: {}", side.name, side.session.status.clone().unwrap_or_default())));
            }
        }
        for (i, status) in ended.into_iter().rev() {
            let side = self.side_games.remove(i);
            if !side.session.post.is_empty() && !side.session.post_done {
                self.run_hook_script(&side.id, &side.session.post);
            }
            if side.session.failed.is_some() {
                self.last_failure = side.session.failed.clone();
                self.last_tail = side.session.tail.iter().cloned().collect();
            }
            self.finish_session(&side.id, side.session);
            self.toast_tone(status, 5);
            self.sizes.invalidate();
        }
        if self.game_log.len() > 6000 {
            self.game_log.drain(..2000);
        }
        if let Some(toast) = &self.toast
            && toast.at.elapsed().as_secs_f32() > 6.0 {
                self.toast = None;
            }
    }

    fn poll_task(&mut self) {
        let Some(task) = &mut self.task else { return };
        let was_done = task.done;
        task.poll();
        if was_done || !task.done {
            return;
        }
        // The task has just finished.
        let ok = task.result.as_ref().map(|r| r.is_ok()).unwrap_or(false);
        let title = task.title.clone();
        let result = task.result.clone();
        let logs = task.logs.clone();
        let Some(after) = self.after_task.take() else { return };
        match after {
            AfterTask::Components => {
                self.refresh_components();
                self.facts.at = None;
            }
            AfterTask::StartAfterSetup(id) => {
                if ok {
                    match id {
                        Some(id) => self.start_side(&id),
                        None => self.start_game(),
                    }
                } else {
                    self.report_error("Setup failed", "The build's Proton prefix could not be set up, so it was not started. See the log.");
                }
            }
            AfterTask::Environment => {
                if ok {
                    self.resolved_env = Some(logs.join("\n"));
                }
            }
            AfterTask::Installed => {
                let tag = title.trim_start_matches("Install ").to_string();
                self.st.prefs.install_history.push(state::HistoryEntry { tag, asset: String::new(), at: util::now_secs(), ok });
                if self.st.prefs.install_history.len() > 30 {
                    self.st.prefs.install_history.remove(0);
                }
                self.st.save_prefs();
                if ok {
                    self.refresh_catalog();
                    self.reload_env();
                    self.verify_exe();
                    self.refresh_components();
                    self.rescan_caps();
                    self.sync_library_versions();
                    self.facts.at = None;
                    self.toast("Build installed. The first start after an install rebuilds shaders.");
                }
            }
            AfterTask::RegisterInstall(mut install) => {
                if ok && install.path.exists() {
                    install.layout = library::detect_layout(&install.path);
                    if install.version.is_empty() {
                        install.version = match install.kind {
                            library::InstallKind::Clone { .. } => library::checkout_version(&install.path),
                            _ => builds::build_info(&install.path).map(|b| b.tag).unwrap_or_default(),
                        };
                    }
                    // New builds get their own caches; an update of a source
                    // keeps the storage mode and profile of the version it
                    // replaces, so separate saves and settings carry on.
                    let previous = self
                        .st
                        .library
                        .installs
                        .iter()
                        .filter(|i| i.id != install.id && !install.source.is_empty() && i.source == install.source)
                        .max_by_key(|i| i.added)
                        .cloned();
                    let same = self.install_by_id(&install.id);
                    if let Some(old) = same {
                        // Reinstalling the same build keeps what it had.
                        install.isolation = old.isolation;
                        if install.profile.is_none() {
                            install.profile = old.profile;
                        }
                    } else if install.isolation == library::Isolation::Shared {
                        install.isolation = library::Isolation::Caches;
                    }
                    if let Some(prev) = previous.filter(|_| self.install_by_id(&install.id).is_none()) {
                        if prev.isolation == library::Isolation::Separate {
                            install.isolation = library::Isolation::Separate;
                        }
                        if install.profile.is_none() {
                            install.profile = prev.profile.clone();
                        }
                    }
                    self.st.prepare_build_cache(&install);
                    self.st.library.installs.retain(|i| i.id != install.id);
                    let id = install.id.clone();
                    let runnable = install.layout.runnable();
                    let pending_build = self.pending_builds.remove(&id);
                    self.st.library.installs.push(install);
                    self.st.save_library();
                    let wanted = if pending_build && !runnable {
                        false
                    } else {
                        let wanted = self.activate_next.as_deref() == Some(id.as_str());
                        if wanted {
                            self.activate_next = None;
                        }
                        wanted
                    };
                    if self.auto_hidden || self.game.is_some() {
                        let name = self.install_by_id(&id).map(|i| i.name).unwrap_or_default();
                        self.notify("Build installed", &name);
                    }
                    if runnable && (wanted || self.st.library.active.is_none()) {
                        self.activate_install(&id);
                        if self.st.prefs.auto_components {
                            let ids = self.missing_recommended();
                            if !ids.is_empty() {
                                self.auto_install(ids);
                            }
                        }
                    }
                    if pending_build && !runnable {
                        let name = self.install_by_id(&id).map(|i| i.name).unwrap_or_default();
                        let how = self.install_by_id(&id).and_then(|i| ops::build_method(&i));
                        if let Some(how) = how {
                            self.toast(format!("Cloned {name}; building from source ({how})…"));
                            self.build_install(&id);
                        } else {
                            if self.activate_next.as_deref() == Some(id.as_str()) {
                                self.activate_next = None;
                            }
                            self.toast_tone(
                                format!("Cloned {name}, but no recognised build file (build.sh, Cargo.toml, CMakeLists.txt, Makefile, package.json…) was found. Set a start command in Launch settings."),
                                2,
                            );
                        }
                    }
                } else {
                    self.pending_builds.remove(&install.id);
                    if self.activate_next.as_deref() == Some(install.id.as_str()) {
                        self.activate_next = None;
                    }
                    let installer = matches!(&install.kind, library::InstallKind::Release { asset, .. } if crate::builds::is_installer_name(asset));
                    if installer
                        && !install.source.trim().is_empty()
                        && crate::core::library::git_available()
                        && self.fallback_used.insert(install.source.clone())
                    {
                        self.toast_tone(
                            format!("{} could not be unpacked; cloning and building from source instead.", install.name),
                            2,
                        );
                        self.clone_and_build_source(&install.source, true);
                    } else if installer {
                        let tail = logs.iter().rev().take(20).cloned().collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
                        let err = match &result {
                            Some(Err(e)) => e.clone(),
                            _ => "the installer could not be unpacked".into(),
                        };
                        self.report_error(
                            format!("Could not unpack {}", install.name),
                            format!("{err}\n\n{tail}\n\nInstall 7-Zip, innoextract or msitools, or try another build."),
                        );
                    }
                }
            }
            AfterTask::RefreshInstall(id) => {
                if let Some(i) = self.st.library.installs.iter_mut().find(|i| i.id == id) {
                    i.layout = library::detect_layout(&i.path);
                    if matches!(i.kind, library::InstallKind::Clone { .. }) {
                        let v = library::checkout_version(&i.path);
                        if !v.is_empty() {
                            i.version = v;
                        }
                    }
                }
                if let Some(i) = self.install_by_id(&id) {
                    self.st.prepare_build_cache(&i);
                }
                self.st.save_library();
                self.git_summaries.clear();
                if self.st.library.active.as_deref() == Some(id.as_str()) {
                    self.rescan_caps();
                }
                if self.activate_next.as_deref() == Some(id.as_str()) {
                    self.activate_next = None;
                    let runnable = self.install_by_id(&id).map(|i| i.layout.runnable()).unwrap_or(false);
                    if runnable {
                        self.activate_install(&id);
                    } else {
                        let name = self.install_by_id(&id).map(|i| i.name).unwrap_or_default();
                        self.toast_tone(
                            format!("Build finished for {name}, but no runnable program was found. Set a start command in Launch settings or check the build log."),
                            2,
                        );
                    }
                }
            }
            AfterTask::BuildFinished(id) => {
                if let Some(i) = self.st.library.installs.iter_mut().find(|i| i.id == id) {
                    i.layout = library::detect_layout(&i.path);
                    if matches!(i.kind, library::InstallKind::Clone { .. }) {
                        let v = library::checkout_version(&i.path);
                        if !v.is_empty() {
                            i.version = v;
                        }
                    }
                }
                if let Some(i) = self.install_by_id(&id) {
                    self.st.prepare_build_cache(&i);
                }
                self.st.save_library();
                self.git_summaries.clear();
                if self.st.library.active.as_deref() == Some(id.as_str()) {
                    self.rescan_caps();
                }
                let built = matches!(result, Some(Ok(_)));
                let runnable = self.install_by_id(&id).map(|i| i.layout.runnable()).unwrap_or(false);
                let was_wanted = self.activate_next.as_deref() == Some(id.as_str());
                if was_wanted {
                    self.activate_next = None;
                }
                if built && runnable {
                    if was_wanted {
                        self.activate_install(&id);
                    }
                } else {
                    let name = self.install_by_id(&id).map(|i| i.name.clone()).unwrap_or_default();
                    let why = format!("Source build of {name} did not yield a runnable program.");
                    let install = self.install_by_id(&id);
                    let mut cross_started = false;
                    if let Some(install) = &install
                        && self.st.os == crate::core::platform::Os::Linux
                        && !self.cross_tried.contains(&id)
                        && let Some(how) = crate::core::cross::cross_how(install)
                        && (crate::core::cross::windows_only(&install.path)
                            || matches!(how.as_str(), "go build" | "dotnet build"))
                        && crate::core::cross::host_missing(&how).is_empty()
                    {
                        self.cross_tried.insert(id.clone());
                        self.start_cross_build(&id);
                        cross_started = true;
                    } else if let Some(install) = &install
                        && self.st.os == crate::core::platform::Os::Linux
                        && self.cross_tried.contains(&id)
                        && !self.cross_msvc_tried.contains(&id)
                        && let Some(how) = crate::core::cross::cross_how(install)
                        && crate::core::cross::supports_msvc(&how)
                        && crate::core::cross::host_missing(&how).is_empty()
                    {
                        self.cross_msvc_tried.insert(id.clone());
                        self.start_msvc_cross_build(&id);
                        cross_started = true;
                    }
                    if !cross_started && !install.is_some_and(|i| self.try_release_fallback(&i, &why)) {
                        if built {
                            self.toast_tone(
                                format!("Build finished for {name}, but no runnable program was found. Set a start command in Launch settings."),
                                2,
                            );
                        } else {
                            let tail = logs.iter().rev().take(30).cloned().collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
                            self.report_error(
                                format!("Could not build {name}"),
                                format!("The build command failed on this PC.\n\n{tail}\n\nCheck the Toolkit → Source build prerequisites for missing tools."),
                            );
                        }
                    }
                }
            }
            AfterTask::CrossTools(id) => match result.as_ref() {
                Some(Ok(_)) => self.build_install_cross(&id),
                Some(Err(err)) => {
                    self.report_error(
                        "Could not install the Windows cross-build tools",
                        format!("{err}\n\nInstall innoextract/msitools or 7-Zip for a release package, or install mingw-w64-gcc + rustup target x86_64-pc-windows-gnu manually."),
                    );
                    if let Some(install) = self.install_by_id(&id) {
                        self.try_release_fallback(&install, "The Windows cross-build tools could not be installed.");
                    }
                }
                None => {}
            },
            AfterTask::XwinTools(id) => match result.as_ref() {
                Some(Ok(_)) => self.build_install_msvc_cross(&id),
                Some(Err(err)) => {
                    self.report_error(
                        "Could not install the MSVC cross-build tools",
                        format!("{err}\n\nInstall clang and lld, or a release package with 7-Zip/innoextract/msitools."),
                    );
                    if let Some(install) = self.install_by_id(&id) {
                        self.try_release_fallback(&install, "The MSVC cross-build tools could not be installed.");
                    }
                }
                None => {}
            },
            AfterTask::RemoveInstall(id) => match result {
                Some(Ok(message)) => {
                    self.st.prefs.last_played.remove(&id);
                    self.st.save_prefs();
                    let removed_path = self.install_by_id(&id).map(|i| i.path);
                    let note = removed_path.map(|p| self.remove_build_shortcuts(&p)).unwrap_or_default();
                    let message = format!("{message}{note}");
                    if let Some((del, dir)) = self.delete_data_after.take()
                        && del == id
                        && dir.exists()
                        && dir != self.st.base_data_dir()
                    {
                        self.delete_build_data(&dir);
                    }
                    self.st.library.installs.retain(|i| i.id != id);
                    if self.st.library.active.as_deref() == Some(id.as_str()) {
                        self.st.library.active = None;
                        self.rescan_caps();
                    }
                    self.st.save_library();
                    let fallback = if self.st.library.active.is_none() {
                        self.st.library.installs.iter().filter(|i| i.layout.runnable()).max_by_key(|i| i.added).map(|i| i.id.clone())
                    } else {
                        None
                    };
                    if let Some(next) = fallback {
                        self.activate_install(&next);
                    }
                    self.sizes.invalidate();
                    self.facts.at = None;
                    self.toast(message);
                }
                Some(Err(err)) if err == "cancelled" => {
                    self.toast_tone("Deletion cancelled; the remaining files were kept.", 2);
                }
                Some(Err(err)) => {
                    let recent = logs.iter().rev().take(40).cloned().collect::<Vec<_>>().join("\n");
                    self.report_error(
                        "Could not delete the build",
                        format!("{err}\n\nThe library entry was kept so you can retry.\n\nRecent log:\n{recent}"),
                    );
                }
                None => {}
            },
        }
    }
}

/// Cheap change stamp for a config file: modification time and size.
pub fn file_stamp(path: Option<PathBuf>) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path?).ok()?;
    let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some((modified, meta.len()))
}
