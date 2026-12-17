//! Linux controller device access check and udev helper.
//!
//! Wine/SDL read controllers through /dev/input/event* and /dev/hidraw*. Some
//! pads (HORI, third-party Switch/XInput clones) are only classified as hidraw
//! or a plain input device, so logind's default uaccess rule leaves them
//! root-only and games see "connected" with no button data. One udev rule
//! grants the logged-in session (ACL) access to controller nodes.

use std::fs::File;
use std::path::{Path, PathBuf};

pub const RULE_FILE: &str = "70-llauncher-gamepads.rules";

pub fn rule_text() -> &'static str {
    "# Installed by LLauncher: let the desktop session read game controllers\n# through evdev and raw HID (Steam-style uaccess ACL).\nKERNEL==\"hidraw*\", SUBSYSTEM==\"hidraw\", TAG+=\"uaccess\", MODE=\"0660\"\nSUBSYSTEM==\"hidraw\", ENV{ID_INPUT_JOYSTICK}==\"1\", TAG+=\"uaccess\", MODE=\"0660\"\nSUBSYSTEM==\"input\", KERNEL==\"event*\", ENV{ID_INPUT_JOYSTICK}==\"1\", TAG+=\"uaccess\", MODE=\"0660\"\nSUBSYSTEM==\"input\", KERNEL==\"event*\", ATTRS{name}==\"*[Gg]amepad*\", TAG+=\"uaccess\", MODE=\"0660\"\nSUBSYSTEM==\"input\", KERNEL==\"event*\", ATTRS{name}==\"*[Cc]ontroller*\", TAG+=\"uaccess\", MODE=\"0660\"\n"
}

fn looks_like_pad(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["gamepad", "controller", "joystick", "dualsense", "dualshock", "xbox"]
        .iter()
        .any(|k| n.contains(k))
}

fn readable(path: &Path) -> bool {
    File::open(path).is_ok()
}

/// Controller device nodes that exist but this user cannot open.
pub fn unreadable() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut check = |name: String, path: PathBuf| {
        if looks_like_pad(&name) && !readable(&path) {
            if !out.iter().any(|(_, p)| p == &path.display().to_string()) {
                out.push((name.trim().to_string(), path.display().to_string()));
            }
        }
    };
    if let Ok(entries) = std::fs::read_dir("/sys/class/input") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !(name.starts_with("event") || name.starts_with("js")) {
                continue;
            }
            let dev_name = std::fs::read_to_string(entry.path().join("device/name")).unwrap_or_default();
            check(dev_name, PathBuf::from("/dev/input").join(name));
        }
    }
    if let Ok(entries) = std::fs::read_dir("/sys/class/hidraw") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let uevent = std::fs::read_to_string(entry.path().join("device/uevent")).unwrap_or_default();
            let hid_name = uevent
                .lines()
                .find_map(|l| l.strip_prefix("HID_NAME="))
                .unwrap_or("")
                .to_string();
            check(hid_name, PathBuf::from("/dev").join(name));
        }
    }
    out
}

pub fn status_text() -> String {
    if cfg!(not(target_os = "linux")) {
        return "Controller permissions are managed by Windows.".into();
    }
    let bad = unreadable();
    if bad.is_empty() {
        "Controllers look readable.".into()
    } else {
        let names: Vec<String> = bad.iter().map(|(n, _)| n.clone()).collect();
        format!("Permission problem: the launcher cannot read {} controller device node(s) ({}). Games may see the pad but get no input.", bad.len(), names.join(", "))
    }
}

/// Write the rule to the launcher config folder and install it with pkexec;
/// then reload udev and trigger the input/hidraw devices immediately.
pub fn install(config_dir: &Path) -> Result<(), String> {
    if cfg!(not(target_os = "linux")) {
        return Err("only needed on Linux".into());
    }
    let tmp = config_dir.join(RULE_FILE);
    std::fs::write(&tmp, rule_text()).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
    let quoted = tmp.display().to_string().replace('\'', "'\\''");
    let script = format!(
        "install -m 0644 '{quoted}' /etc/udev/rules.d/{RULE_FILE} && udevadm control --reload-rules && udevadm trigger --subsystem-match=input --subsystem-match=hidraw"
    );
    let out = std::process::Command::new("pkexec")
        .args(["sh", "-c", &script])
        .output()
        .map_err(|e| format!("could not run pkexec: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "authorisation cancelled or failed".into() } else { err });
    }
    Ok(())
}
