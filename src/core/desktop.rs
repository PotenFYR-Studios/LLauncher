//! Desktop entries / shortcuts and icons, for both target platforms.

use std::path::{Path, PathBuf};

use crate::platform::Os;
use crate::state::State;
use crate::util;

pub struct DesktopTargets {
    pub desktop: bool,
    pub menu: bool,
    pub name: String,
    pub comment: String,
    pub icon: Option<PathBuf>,
}

pub struct Created {
    pub paths: Vec<PathBuf>,
    pub messages: Vec<String>,
}

pub fn launcher_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("llauncher"))
}

pub fn install_icon(png: &Path, state: &State) -> Option<PathBuf> {
    if !png.is_file() {
        return None;
    }
    let target_dir = if state.os == Os::Linux {
        util::home_dir()
            .join(".local/share/icons/hicolor/512x512/apps")
    } else {
        state.config_dir.join("icons")
    };
    // A Windows shortcut wants a real .ico; a desktop entry wants a PNG.
    let (target, format) = if state.os == Os::Linux {
        (target_dir.join("gta6-larp.png"), image::ImageFormat::Png)
    } else {
        (target_dir.join("gta6-larp.ico"), image::ImageFormat::Ico)
    };
    if std::fs::create_dir_all(&target_dir).is_err() {
        return Some(png.to_path_buf());
    }
    // Resize once; a 512px icon keeps the desktop crisp without shipping bulk.
    match image::open(png) {
        Ok(image) => {
            let size = if state.os == Os::Linux { 512 } else { 256 };
            let resized = image.resize(size, size, image::imageops::FilterType::Lanczos3);
            let _ = resized.save_with_format(&target, format);
            Some(target)
        }
        Err(_) => {
            let _ = std::fs::copy(png, &target);
            Some(target)
        }
    }
}

pub fn create(state: &State, targets: &DesktopTargets) -> Result<Created, String> {
    let exe = launcher_exe();
    let icon = targets
        .icon
        .clone()
        .and_then(|p| install_icon(&p, state))
        .or_else(|| targets.icon.clone());
    let mut created = Created { paths: Vec::new(), messages: Vec::new() };

    match state.os {
        Os::Linux => {
            let content = format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name={name}\n\
                 Comment={comment}\n\
                 Exec={exec}\n\
                 Path={path}\n\
                 Icon={icon}\n\
                 Terminal=false\n\
                 Categories=Game;\n\
                 StartupNotify=false\n\
                 StartupWMClass=larp.exe\n",
                name = targets.name,
                comment = targets.comment,
                exec = shell_exec(&exe, &state.root),
                path = state.root.display(),
                icon = icon.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            );
            let mut destinations = Vec::new();
            if targets.desktop {
                destinations.push(util::home_dir().join("Desktop"));
                if let Some(xdg) = std::env::var_os("XDG_DESKTOP_DIR") {
                    destinations.push(PathBuf::from(xdg));
                }
            }
            let mut paths = Vec::new();
            if targets.menu {
                paths.push(util::home_dir().join(".local/share/applications"));
            }
            paths.extend(destinations);
            for dir in paths {
                if let Err(err) = std::fs::create_dir_all(&dir) {
                    created.messages.push(format!("{}: {err}", dir.display()));
                    continue;
                }
                let file = dir.join(format!("{}.desktop", slug(&targets.name)));
                if let Err(err) = util::write_text(&file, &content) {
                    created.messages.push(format!("{}: {err}", file.display()));
                    continue;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755));
                }
                // Mark trusted so KDE/GNOME let it start without a dialog.
                let _ = std::process::Command::new("gio")
                    .args(["set", &file.display().to_string(), "metadata::trusted", "true"])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
                created.paths.push(file);
            }
        }
        Os::Windows => {
            if targets.desktop {
                let dir = windows_desktop_dir();
                let file = dir.join(format!("{}.lnk", targets.name));
                match create_lnk(&file, &exe, &state.root, icon.as_deref(), &targets.comment) {
                    Ok(()) => created.paths.push(file),
                    Err(err) => created.messages.push(err),
                }
            }
            if targets.menu {
                let dir = std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| util::home_dir().join("AppData/Roaming"))
                    .join("Microsoft/Windows/Start Menu/Programs");
                let file = dir.join(format!("{}.lnk", targets.name));
                match create_lnk(&file, &exe, &state.root, icon.as_deref(), &targets.comment) {
                    Ok(()) => created.paths.push(file),
                    Err(err) => created.messages.push(err),
                }
            }
        }
        Os::Other => return Err("desktop shortcuts are only made on Linux and Windows".into()),
    }

    if created.paths.is_empty() {
        return Err(if created.messages.is_empty() {
            "nothing was created".into()
        } else {
            created.messages.join("; ")
        });
    }
    Ok(created)
}

fn shell_exec(exe: &Path, root: &Path) -> String {
    // Quote for the desktop-entry Exec key: run the launcher with --play so the
    // icon goes straight to the game with the chosen profile.
    let exe_text = exe.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
    let root_text = root.display().to_string();
    let _ = root_text;
    format!("\"{exe_text}\" --play")
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if matches!(c, ' ' | '-' | '_' | '(' | ')') {
            out.push('-');
        }
    }
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() { "gta6-larp".into() } else { trimmed }
}

pub fn existing_entries(state: &State, name: &str) -> Vec<PathBuf> {
    let slug = slug(name);
    let mut out = Vec::new();
    if state.os == Os::Linux {
        for dir in [
            util::home_dir().join("Desktop"),
            util::home_dir().join(".local/share/applications"),
        ] {
            let file = dir.join(format!("{slug}.desktop"));
            if file.exists() {
                out.push(file);
            }
        }
    } else {
        let mut paths = vec![windows_desktop_dir().join(format!("{slug}.lnk"))];
        if let Some(appdata) = std::env::var_os("APPDATA") {
            paths.push(
                PathBuf::from(appdata)
                    .join("Microsoft/Windows/Start Menu/Programs")
                    .join(format!("{slug}.lnk")),
            );
        }
        for file in paths {
            if file.exists() {
                out.push(file);
            }
        }
    }
    out
}

/// Folders this launcher writes Linux desktop entries into.
fn entry_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![util::home_dir().join("Desktop"), util::home_dir().join(".local/share/applications")];
    if let Some(xdg) = std::env::var_os("XDG_DESKTOP_DIR").map(PathBuf::from)
        && !dirs.contains(&xdg) {
            dirs.push(xdg);
        }
    dirs
}

/// The `Path=` of a desktop entry this launcher made (its Exec runs the
/// launcher with --play), or None for any other file.
fn our_entry_path(text: &str) -> Option<PathBuf> {
    let exec = text.lines().find_map(|l| l.strip_prefix("Exec="))?;
    let ours = exec.contains("llauncher") || exec.contains("larp-launcher");
    if !ours || !exec.contains("--play") {
        return None;
    }
    text.lines().find_map(|l| l.strip_prefix("Path=")).map(|p| PathBuf::from(p.trim()))
}

/// Desktop entries (Linux) this launcher made for a build folder: what to
/// remove when that build is deleted or forgotten. Windows shortcuts start
/// the launcher itself and do not name a build, so they are kept.
pub fn entries_for_build(state: &State, root: &Path) -> Vec<PathBuf> {
    if state.os != Os::Linux {
        return Vec::new();
    }
    let same = |a: &Path| a == root || (std::fs::canonicalize(a).ok().is_some() && std::fs::canonicalize(a).ok() == std::fs::canonicalize(root).ok());
    entries_where(|path| same(path))
}

/// Desktop entries (Linux) this launcher made whose build folder no longer
/// exists: left behind by a build deleted outside the launcher.
pub fn stale_entries(state: &State) -> Vec<PathBuf> {
    if state.os != Os::Linux {
        return Vec::new();
    }
    entries_where(|path| !path.as_os_str().is_empty() && !path.exists())
}

fn entries_where(keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in entry_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let file = entry.path();
            if file.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(text) = util::read_text(&file) else { continue };
            if let Some(path) = our_entry_path(&text)
                && keep(&path) && !out.contains(&file) {
                    out.push(file);
                }
        }
    }
    out
}

pub fn remove(paths: &[PathBuf]) -> Vec<String> {
    let mut messages = Vec::new();
    for path in paths {
        match std::fs::remove_file(path) {
            Ok(()) => messages.push(format!("removed {}", path.display())),
            Err(err) => messages.push(format!("{}: {err}", path.display())),
        }
    }
    messages
}

#[cfg(windows)]
fn windows_desktop_dir() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let candidates = [
            PathBuf::from(&profile).join("Desktop"),
            PathBuf::from(&profile).join("OneDrive").join("Desktop"),
        ];
        for candidate in candidates {
            if candidate.exists() {
                return candidate;
            }
        }
        return PathBuf::from(profile).join("Desktop");
    }
    util::home_dir().join("Desktop")
}

#[cfg(not(windows))]
fn windows_desktop_dir() -> PathBuf {
    util::home_dir().join("Desktop")
}

#[cfg(windows)]
fn create_lnk(
    path: &Path,
    exe: &Path,
    workdir: &Path,
    icon: Option<&Path>,
    description: &str,
) -> Result<(), String> {
    let icon_line = icon
        .map(|p| format!("$s.IconLocation='{}'", p.display()))
        .unwrap_or_default();
    let script = format!(
        "$w=New-Object -ComObject WScript.Shell; \
         $s=$w.CreateShortcut('{path}'); \
         $s.TargetPath='{exe}'; \
         $s.Arguments='--play'; \
         $s.WorkingDirectory='{dir}'; \
         $s.Description='{desc}'; \
         {icon}; \
         $s.Save()",
        path = path.display(),
        exe = exe.display(),
        dir = workdir.display(),
        desc = description.replace('\'', "''"),
        icon = icon_line,
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| format!("powershell: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "shortcut failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn create_lnk(
    _path: &Path,
    _exe: &Path,
    _workdir: &Path,
    _icon: Option<&Path>,
    _description: &str,
) -> Result<(), String> {
    Err("shortcuts are not supported here".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_only_our_play_entries() {
        let ours = "[Desktop Entry]\nName=GTA VI (Larp)\nExec=\"/opt/llauncher/llauncher\" --play\nPath=/games/Larp\n";
        assert_eq!(our_entry_path(ours), Some(PathBuf::from("/games/Larp")));
        // Another app's entry, and our launcher without --play, are left alone.
        assert_eq!(our_entry_path("[Desktop Entry]\nExec=firefox\nPath=/games/Larp\n"), None);
        assert_eq!(our_entry_path("[Desktop Entry]\nExec=/opt/llauncher/llauncher\nPath=/games/Larp\n"), None);
        // No Path= line: nothing to match against a build.
        assert_eq!(our_entry_path("[Desktop Entry]\nExec=llauncher --play\n"), None);
    }
}
