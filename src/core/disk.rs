//! Free space on the drive that holds a path.

use std::path::Path;

/// Bytes available to this user on the file system holding `path` (or its
/// nearest existing parent).
pub fn free_space(path: &Path) -> Option<u64> {
    let mut p = path;
    while !p.exists() {
        p = p.parent()?;
    }
    imp(p)
}

#[cfg(unix)]
fn imp(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid NUL-terminated path and `st` a valid out pointer.
    let rc = unsafe { libc::statvfs(c.as_ptr(), &mut st) };
    (rc == 0).then(|| st.f_bavail as u64 * st.f_frsize as u64)
}

#[cfg(windows)]
fn imp(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut free: u64 = 0;
    // SAFETY: `wide` is NUL-terminated; the out pointers are valid or null.
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
    };
    (ok != 0).then_some(free)
}

#[cfg(not(any(unix, windows)))]
fn imp(_path: &Path) -> Option<u64> {
    None
}

/// An error text when `need` bytes (plus a safety margin) do not fit.
pub fn check(path: &Path, need: u64, what: &str) -> Result<(), String> {
    let Some(free) = free_space(path) else { return Ok(()) };
    let margin = 2 * 1024 * 1024 * 1024u64;
    if free < need.saturating_add(margin) {
        return Err(format!(
            "Not enough disk space for {what}: about {} needed (plus 2 GiB to spare), {} free on the drive of {}.",
            crate::core::util::human_bytes(need),
            crate::core::util::human_bytes(free),
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn free_space_of_temp_dir() {
        let free = super::free_space(&std::env::temp_dir().join("does/not/exist/yet"));
        assert!(free.unwrap_or(1) > 0);
    }
}
