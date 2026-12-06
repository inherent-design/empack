//! A concurrency-qualified available-space admission observation, not a disk quota.
use super::*;
use std::path::Path;

const FREE_FLOOR: u64 = 512 << 20;

pub(super) fn admit(root: &Dir, path: &Path, requested: Charge) -> Result<u64> {
    let available = available(root, path)?;
    let required = requested
        .bytes
        .checked_add(FREE_FLOOR)
        .context("Available-space admission overflow")?;
    ensure!(
        available >= required,
        "Insufficient available space for private-state retention: observed {available} available bytes; requested {} logical bytes plus {FREE_FLOOR} bytes of free-space margin. Retire eligible settled payloads or choose an explicitly owned state directory before retrying",
        requested.bytes
    );
    Ok(available)
}

#[cfg(unix)]
fn available(root: &Dir, _path: &Path) -> Result<u64> {
    use std::os::fd::AsRawFd;
    let handle = root.try_clone()?.into_std_file();
    let mut value = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: the directory owns its fd and value is a correctly sized output.
    ensure!(
        unsafe { libc::fstatvfs(handle.as_raw_fd(), value.as_mut_ptr()) } == 0,
        "Cannot observe available private-state space: {}",
        std::io::Error::last_os_error()
    );
    // SAFETY: successful fstatvfs initialized the complete output structure.
    let value = unsafe { value.assume_init() };
    (value.f_bavail as u64)
        .checked_mul(value.f_frsize as u64)
        .context("Available private-state space counter overflow")
}

#[cfg(windows)]
fn available(root: &Dir, path: &Path) -> Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    // Windows exposes this observation by path. Bind it back to the held root;
    // cooperative writers and external free-space changes remain explicit limits.
    let binding = native::directory_identity(root)?;
    let selected = crate::engine::publication::open_private_directory(path, false)?;
    ensure!(
        native::directory_identity(&selected)? == binding,
        "Private-state root moved before free-space observation"
    );
    let mut path = path.as_os_str().encode_wide().collect::<Vec<_>>();
    ensure!(!path.contains(&0), "Private-state path contains NUL");
    path.push(0);
    let mut bytes = 0u64;
    // SAFETY: path is NUL terminated and bytes is a live u64 output; other outputs are optional.
    ensure!(
        unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                path.as_ptr(),
                &mut bytes,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } != 0,
        "Cannot observe available private-state space: {}",
        std::io::Error::last_os_error()
    );
    ensure!(
        native::directory_identity(root)? == binding,
        "Private-state root changed during free-space observation"
    );
    Ok(bytes)
}
