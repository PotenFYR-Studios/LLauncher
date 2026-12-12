//! KWin helper for Wayland.
//!
//! A Wayland client cannot unminimize its own window. KWin exposes a small
//! scripting API, so on KDE Plasma Wayland we ask the compositor to restore the
//! window after the tray's Show or when the game exits. On X11, Windows and
//! other desktops this is a no-op.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::path::PathBuf;

/// Ask KWin to restore the launcher window. Runs off the UI thread and never
/// blocks or panics the launcher when qdbus or the script fails.
pub fn restore_window() {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    if !desktop.contains("kde") {
        return;
    }
    std::thread::spawn(|| {
        let _ = restore();
    });
}

fn restore() -> Result<(), String> {
    let qdbus = ["qdbus6", "qdbus"]
        .into_iter()
        .find(|program| crate::procs::which(program).is_some())
        .ok_or_else(|| "qdbus is not installed".to_string())?;
    let name = format!("llauncher_show_{}", std::process::id());
    let path: PathBuf = std::env::temp_dir().join(format!("{name}.js"));
    let script = r#"
(function () {
    var list = workspace.windowList ? workspace.windowList() : workspace.clientList();
    for (var i = 0; i < list.length; i++) {
        var w = list[i];
        var rc = String(w.resourceClass || '').toLowerCase();
        var rn = String(w.resourceName || '').toLowerCase();
        if (rc.indexOf('llauncher') >= 0 || rn.indexOf('llauncher') >= 0) {
            if (w.minimized) { w.minimized = false; }
            if (workspace.activeWindow !== undefined) { workspace.activeWindow = w; }
            else { workspace.activeClient = w; }
        }
    }
})();
"#;
    std::fs::write(&path, script).map_err(|e| format!("could not write the KWin script: {e}"))?;
    let load = std::process::Command::new(qdbus)
        .args([
            "org.kde.KWin",
            "/Scripting",
            "org.kde.kwin.Scripting.loadScript",
            &path.to_string_lossy(),
            &name,
        ])
        .output();
    let loaded = load.map(|o| o.status.success()).unwrap_or(false);
    if !loaded {
        let _ = std::fs::remove_file(&path);
        return Err("KWin refused the restore script".into());
    }
    let _ = std::process::Command::new(qdbus)
        .args(["org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting.start"])
        .status();
    // Give the script a moment to run, then drop it so repeated shows do not
    // pile scripts up in the compositor.
    std::thread::sleep(std::time::Duration::from_millis(400));
    let _ = std::process::Command::new(qdbus)
        .args([
            "org.kde.KWin",
            "/Scripting",
            "org.kde.kwin.Scripting.unloadScript",
            &name,
        ])
        .status();
    let _ = std::fs::remove_file(&path);
    Ok(())
}
