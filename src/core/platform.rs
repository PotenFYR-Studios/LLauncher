//! Platform facts: where the program lives, where its data goes, how to start it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::util;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Os {
    Linux,
    Windows,
    Other,
}

impl Os {
    pub fn detect() -> Self {
        if cfg!(target_os = "linux") {
            Os::Linux
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Other
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Os::Linux => "Linux",
            Os::Windows => "Windows",
            Os::Other => "Unsupported",
        }
    }

    pub fn is_linux(self) -> bool {
        self == Os::Linux
    }

    pub fn is_windows(self) -> bool {
        self == Os::Windows
    }
}

/// Where the launcher and the larp package live.
pub fn program_root() -> PathBuf {
    if let Ok(explicit) = std::env::var("LARP_ROOT") {
        let p = util::expand_path(&explicit);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }

    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));

    // A release package keeps the launcher beside bin/ and linux/; a source
    // checkout keeps it under launcher/.
    let mut candidates = vec![
        exe_dir.clone(),
        exe_dir.parent().unwrap_or(&exe_dir).to_path_buf(),
        exe_dir.parent().and_then(Path::parent).unwrap_or(&exe_dir).to_path_buf(),
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    ];
    // Walk up from the current dir too, in case the user started it from a shell.
    let mut walk = std::env::current_dir().ok();
    for _ in 0..3 {
        let Some(dir) = walk else { break };
        candidates.push(dir.clone());
        walk = dir.parent().map(Path::to_path_buf);
    }

    for candidate in candidates {
        if candidate.join("bin").join("larp.exe").exists()
            || candidate.join("linux").join("run.sh").exists()
        {
            return candidate;
        }
    }
    exe_dir
}

/// Default per-user config folder (holds launcher.json, accounts.json).
pub fn default_config_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("larp");
        }
        return util::home_dir().join("AppData").join("Roaming").join("larp");
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("larp");
    }
    util::home_dir().join(".config").join("larp")
}

pub fn default_data_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("larp");
        }
        return util::home_dir().join("AppData").join("Local").join("larp");
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("larp");
    }
    util::home_dir().join(".local").join("share").join("larp")
}

pub fn default_cache_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("larp").join("cache");
        }
        return util::home_dir().join("AppData").join("Local").join("larp").join("cache");
    }
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        return PathBuf::from(xdg).join("larp");
    }
    util::home_dir().join(".cache").join("larp")
}

/// Steam's compatibility tools folders, most specific first.
pub fn proton_dirs() -> Vec<PathBuf> {
    let home = util::home_dir();
    if cfg!(windows) {
        return Vec::new();
    }
    vec![
        home.join(".local/share/Steam/compatibilitytools.d"),
        home.join(".steam/steam/compatibilitytools.d"),
        home.join(".steam/root/compatibilitytools.d"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/compatibilitytools.d"),
        home.join(".local/share/Steam/steamapps/common"),
    ]
}

/// Turn a host path into the `Z:\...` form Wine/Proton sees.
pub fn to_wine_path(path: &Path) -> String {
    let text = path.display().to_string();
    format!("Z:{}", text.replace('/', "\\"))
}
