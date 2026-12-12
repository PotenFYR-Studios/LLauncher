//! Child processes and background tasks.
//!
//! Everything that can block (network, an extraction, a shader run) goes through
//! a `Task`, which streams log lines and progress back to the UI thread.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{Receiver, Sender, channel};

use crate::util;

pub enum TaskMsg {
    Log(String),
    Progress(f32, String),
    Done(Result<String, String>),
}

pub struct Task {
    pub title: String,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub started: std::time::Instant,
    pub rx: Receiver<TaskMsg>,
    pub logs: Vec<String>,
    pub progress: f32,
    pub stage: String,
    pub done: bool,
    pub result: Option<Result<String, String>>,
}

impl Task {
    pub fn spawn<F>(title: impl Into<String>, work: F) -> Self
    where
        F: FnOnce(Sender<TaskMsg>) + Send + 'static,
    {
        Self::spawn_cancellable(title, move |tx, _| work(tx))
    }

    /// A task whose worker can see a cancel flag (downloads, clones, scans).
    pub fn spawn_cancellable<F>(title: impl Into<String>, work: F) -> Self
    where
        F: FnOnce(Sender<TaskMsg>, std::sync::Arc<std::sync::atomic::AtomicBool>) + Send + 'static,
    {
        let (tx, rx) = channel();
        let title = title.into();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            work(tx, flag);
        });
        Self {
            title,
            cancel,
            started: std::time::Instant::now(),
            rx,
            logs: Vec::new(),
            progress: 0.0,
            stage: String::new(),
            done: false,
            result: None,
        }
    }

    /// Drain pending messages. Returns true while the task is still running.
    pub fn poll(&mut self) -> bool {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                TaskMsg::Log(line) => {
                    self.logs.push(line);
                    if self.logs.len() > 4000 {
                        self.logs.drain(..1000);
                    }
                }
                TaskMsg::Progress(value, stage) => {
                    self.progress = value;
                    self.stage = stage;
                }
                TaskMsg::Done(result) => {
                    self.done = true;
                    if let Ok(text) = &result
                        && !text.trim().is_empty() {
                            self.logs.push(text.clone());
                        }
                    if let Err(err) = &result {
                        self.logs.push(format!("error: {err}"));
                    }
                    self.result = Some(result);
                }
            }
        }
        !self.done
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn cancellable(&self) -> bool {
        !self.done
    }

    pub fn summary(&self) -> Option<&str> {
        self.result.as_ref().map(|r| match r {
            Ok(text) => text.as_str(),
            Err(err) => err.as_str(),
        })
    }
}

pub struct Runner {
    pub child: Child,
    pub started: std::time::Instant,
}

impl Runner {
    pub fn spawn(mut command: Command) -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let child = command.spawn()?;
        Ok(Self { child, started: std::time::Instant::now() })
    }

    pub fn poll(&mut self) -> Option<std::process::ExitStatus> {
        match self.child.try_wait() {
            Ok(Some(status)) => Some(status),
            _ => None,
        }
    }

    /// Ask the whole process tree to end. On Unix this is SIGTERM to the
    /// process group; the caller escalates with [`kill_group`] if it lingers.
    pub fn stop(&mut self) {
        let pid = self.child.id();
        #[cfg(unix)]
        unsafe {
            // Negative pid targets the group, so umu-run's Proton tree goes too.
            libc::kill(-(pid as i32), libc::SIGTERM);
        }
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            let _ = self.child.kill();
        }
    }

    /// The process group id (the child's pid; see `process_group(0)`).
    pub fn group(&self) -> u32 {
        self.child.id()
    }
}

/// Force a process group (or, on Windows, a process tree) to end.
pub fn kill_group(group: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(group as i32), libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &group.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// Politely end one process (used for games started outside this launcher).
pub fn terminate(pid: u32, force: bool) {
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as i32, if force { libc::SIGKILL } else { libc::SIGTERM });
    }
    #[cfg(windows)]
    {
        let mut args = vec!["/PID".to_string(), pid.to_string(), "/T".to_string()];
        if force {
            args.push("/F".into());
        }
        let _ = Command::new("taskkill").args(&args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    }
}

/// A game-related process found on the system.
#[derive(Clone, Debug)]
pub struct GameProc {
    pub pid: u32,
    pub group: u32,
    pub cwd: PathBuf,
    pub cmdline: String,
    /// LARP_LINUX_DATA from its environment, when readable.
    pub data_dir: Option<PathBuf>,
    /// Parent, grandparent, … (to recognise games this launcher started even
    /// when Proton's container moved them to a new process group).
    pub ancestors: Vec<u32>,
}

#[cfg(target_os = "linux")]
fn stat_fields(pid: u32) -> Option<(u32, u32)> {
    // (ppid, pgrp) from /proc/<pid>/stat; the name field may contain spaces.
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = s.rsplit_once(')')?.1;
    let mut it = rest.split_whitespace();
    let _state = it.next()?;
    let ppid = it.next()?.parse().ok()?;
    let pgrp = it.next()?.parse().ok()?;
    Some((ppid, pgrp))
}

/// Processes that look like a running larp game (larp.exe, the game
/// executable, or a launch script of a library build), on Linux.
#[cfg(target_os = "linux")]
pub fn game_processes() -> Vec<GameProc> {
    let me = std::process::id();
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return out };
    for e in entries.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
        if pid == me {
            continue;
        }
        let dir = e.path();
        let Ok(raw) = std::fs::read(dir.join("cmdline")) else { continue };
        if raw.is_empty() {
            continue;
        }
        let cmdline = String::from_utf8_lossy(&raw).replace('\0', " ");
        if !is_game_cmdline(&raw) {
            continue;
        }
        let (mut parent, group) = stat_fields(pid).unwrap_or((0, pid));
        let mut ancestors = Vec::new();
        while parent > 1 && ancestors.len() < 32 {
            ancestors.push(parent);
            parent = stat_fields(parent).map(|(p, _)| p).unwrap_or(0);
        }
        let cwd = std::fs::read_link(dir.join("cwd")).unwrap_or_default();
        let data_dir = std::fs::read(dir.join("environ")).ok().and_then(|env| {
            env.split(|b| *b == 0)
                .filter_map(|kv| std::str::from_utf8(kv).ok())
                .find_map(|kv| kv.strip_prefix("LARP_LINUX_DATA=").map(PathBuf::from))
        });
        out.push(GameProc { pid, group, cwd, cmdline, data_dir, ancestors });
    }
    out
}

/// One of the first arguments is the game's executable itself (a Wine
/// process shows it as `Z:\\…\\larp.exe`), not just text that mentions it.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn is_game_cmdline(raw: &[u8]) -> bool {
    raw.split(|b| *b == 0).take(3).any(|arg| {
        let arg = String::from_utf8_lossy(arg).to_lowercase();
        let base = arg.rsplit(['/', '\\']).next().unwrap_or("");
        base == "larp.exe" || (base.starts_with("game_scarlett") && base.ends_with(".exe"))
    })
}

#[cfg(not(target_os = "linux"))]
pub fn game_processes() -> Vec<GameProc> {
    Vec::new()
}

pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\r' {
            continue;
        }
        out.push(c);
    }
    out
}

pub fn which(bin: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in candidate_names(bin) {
            let candidate = dir.join(&name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn candidate_names(bin: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![format!("{bin}.exe"), format!("{bin}.cmd"), format!("{bin}.bat"), bin.to_string()]
    } else {
        vec![bin.to_string()]
    }
}


pub fn home_relative(path: &Path) -> String {
    let home = util::home_dir();
    if let Ok(stripped) = path.strip_prefix(&home) {
        format!("~/{}", stripped.display())
    } else {
        path.display().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_game_command_lines() {
        assert!(is_game_cmdline(b"Z:\\home\\me\\Larp\\larp.exe\0--x"));
        assert!(is_game_cmdline(b"/usr/bin/wine\0C:\\Game\\game_scarlett_master.exe"));
        assert!(is_game_cmdline(b"larp.exe\090"));
        assert!(!is_game_cmdline(b"/bin/zsh\0-c\0cd x && exec -a larp.exe sleep 90"));
        assert!(!is_game_cmdline(b"vim\0notes-about-larp.exe.txt"));
    }
}
