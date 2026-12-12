//! One launcher per user.
//!
//! Linux takes an advisory `flock` on a file in the config folder; Windows
//! takes a per-session named mutex. Both are released by the operating system
//! when the process exits, so a crash never leaves a stale lock.

/// Held for the lifetime of the window.
pub struct Guard {
    #[cfg(unix)]
    _file: std::fs::File,
    #[cfg(windows)]
    handle: *mut core::ffi::c_void,
}

// The handle is only ever closed on Drop, on the thread that created the guard.
unsafe impl Send for Guard {}

impl Drop for Guard {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            if !self.handle.is_null() {
                windows_sys::Win32::Foundation::CloseHandle(self.handle);
            }
        }
    }
}

/// `Ok(Some(guard))` for the first instance, `Ok(None)` when another copy is
/// already running, `Err` when the lock itself could not be created.
pub fn acquire() -> Result<Option<Guard>, String> {
    #[cfg(unix)]
    {
        acquire_flock()
    }
    #[cfg(windows)]
    {
        acquire_mutex()
    }
    #[cfg(not(any(unix, windows)))]
    {
        Ok(None)
    }
}

#[cfg(unix)]
fn lock_path() -> Result<std::path::PathBuf, String> {
    let dir = crate::platform::default_config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    Ok(dir.join("llauncher.lock"))
}

#[cfg(unix)]
fn acquire_flock() -> Result<Option<Guard>, String> {
    use std::io::Write;
    use std::os::unix::io::AsRawFd;

    let path = lock_path()?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| format!("could not open {}: {e}", path.display()))?;
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    if !locked {
        // EWOULDBLOCK means another launcher owns it; anything else is an I/O
        // problem, and blocking startup over that would be worse.
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
            return Ok(None);
        }
        return Err(format!("could not lock {}: {err}", path.display()));
    }
    let _ = file.set_len(0);
    let _ = writeln!(file, "{}", std::process::id());
    Ok(Some(Guard { _file: file }))
}

#[cfg(windows)]
fn acquire_mutex() -> Result<Option<Guard>, String> {
    use windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS;
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name: Vec<u16> = "Local\\LLauncher.SingleInstance\\0"
        .encode_utf16()
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() {
        return Err(format!(
            "could not create the single-instance mutex: {}",
            std::io::Error::last_os_error()
        ));
    }
    if unsafe { windows_sys::Win32::Foundation::GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { windows_sys::Win32::Foundation::CloseHandle(handle) };
        return Ok(None);
    }
    Ok(Some(Guard { handle }))
}

/// Tell the user why the second window did not open.
pub fn show_already_running() {
    let message = "LLauncher is already running.\n\nUse its window or the tray icon. Two copies would fight over the same settings, save vault and game prefix.";
    #[cfg(target_os = "linux")]
    {
        for (program, args) in [
            (
                "zenity",
                vec![
                    "--error".to_string(),
                    "--no-wrap".to_string(),
                    "--title=LLauncher".to_string(),
                    format!("--text={message}"),
                ],
            ),
            (
                "kdialog",
                vec![
                    "--title".to_string(),
                    "LLauncher".to_string(),
                    "--error".to_string(),
                    message.to_string(),
                ],
            ),
        ] {
            if crate::procs::which(program).is_none() {
                continue;
            }
            if std::process::Command::new(program)
                .args(&args)
                .status()
                .is_ok()
            {
                return;
            }
        }
        eprintln!("{message}");
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
        let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
        let title: Vec<u16> = "LLauncher".encode_utf16().chain(Some(0)).collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        eprintln!("{message}");
    }
}
