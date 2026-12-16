//! Free disk space, for messages that say how much room is left.
use std::path::Path;

/// Bytes available to this user on the volume that holds `path` (or its
/// nearest existing parent). `None` when the system won't say.
pub fn free_bytes(path: &Path) -> Option<u64> {
    let mut path = path;
    while !path.exists() {
        path = path.parent()?;
    }
    imp::free_bytes(path)
}

#[cfg(unix)]
mod imp {
    use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};
    pub fn free_bytes(path: &Path) -> Option<u64> {
        let c = CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: `c` is a valid C string and `stat` a writable statvfs.
        if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)]
        Some(stat.f_bavail as u64 * stat.f_frsize as u64)
    }
}

#[cfg(windows)]
mod imp {
    use std::{os::windows::ffi::OsStrExt, path::Path};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    pub fn free_bytes(path: &Path) -> Option<u64> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut available = 0u64;
        // SAFETY: `wide` is NUL-terminated; the other outputs may be null.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut available,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(available)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_temp_folder_has_some_room() {
        let dir = std::env::temp_dir().join("flint-disk-test-missing/child");
        assert!(super::free_bytes(&dir).unwrap() > 0);
    }
}
