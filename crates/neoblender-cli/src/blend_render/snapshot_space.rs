//! Free bytes available to this user, not the filesystem's nominal capacity.
use std::{io, path::Path};

pub(super) const RESERVE: u64 = 4 << 30;

pub(super) fn can_stage(available: u64, bytes: u64) -> bool {
    available >= RESERVE && bytes <= available - RESERVE
}

// Leave at least half the space above the reserve for other applications.
// Include the managed entries in the pool so repeated checks are stable.
pub(super) fn ceiling(available: u64, managed: u64, configured: u64) -> u64 {
    configured.min(available.saturating_add(managed).saturating_sub(RESERVE) / 2)
}

#[cfg(unix)]
pub(super) fn available(dir: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
    let mut storage = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: path is NUL terminated, storage is writable and read only on success.
    let stat = unsafe {
        if libc::statvfs(path.as_ptr(), storage.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }
        storage.assume_init()
    };
    let bytes = u128::from(stat.f_bavail) * u128::from(stat.f_frsize);
    bytes.try_into().map_err(io::Error::other)
}

#[cfg(windows)]
pub(super) fn available(dir: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, user: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    let mut path: Vec<u16> = dir.as_os_str().encode_wide().collect();
    if path.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    path.push(0);
    let mut bytes = 0;
    // SAFETY: path stays alive, the caller's byte count is writable, totals are optional.
    if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut bytes, std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(bytes)
}

#[cfg(not(any(unix, windows)))]
pub(super) fn available(_dir: &Path) -> io::Result<u64> {
    Err(io::ErrorKind::Unsupported.into())
}
