//! A concurrency-qualified available-space admission observation, not a disk quota.
use super::*;
use std::path::Path;

const MAX_FREE_MARGIN: u64 = 512 << 20;

pub(super) struct Observation {
    pub available: u64,
    pub total: u64,
    pub margin: u64,
}
pub(super) fn admit(root: &Dir, path: &Path, requested: Charge) -> Result<Observation> {
    let (available, total) = available(root, path)?;
    check(available, total, requested.bytes)
}
fn check(available: u64, total: u64, bytes: u64) -> Result<Observation> {
    ensure!(
        total > 0,
        "Filesystem capacity is unavailable; cannot admit retained storage"
    );
    // A fixed desktop-sized margin must not make small, explicitly selected
    // filesystems permanently unusable. Keep 5% of total capacity, capped at 512 MiB.
    let margin = (total / 20).clamp(1, MAX_FREE_MARGIN);
    let requested = bytes;
    let required = requested
        .checked_add(margin)
        .context("Available-space admission overflow")?;
    ensure!(
        available >= required,
        "Insufficient available space for private-state retention: observed {available} available bytes on a {total}-byte filesystem; requested {requested} logical bytes plus {margin} bytes of free-space margin. Retire eligible settled payloads or free space on this filesystem before retrying; preserve the existing state directory for current and recovery-held projects"
    );
    Ok(Observation {
        available,
        total,
        margin,
    })
}

#[cfg(unix)]
// libc's accounting words vary by Unix ABI; the same casts are required on
// narrower ABIs and harmless when those fields already have u64 width.
#[allow(clippy::unnecessary_cast)]
fn available(root: &Dir, _path: &Path) -> Result<(u64, u64)> {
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
    let unit = value.f_frsize as u64;
    ensure!(unit > 0, "Filesystem accounting unit is unavailable");
    let available = (value.f_bavail as u64)
        .checked_mul(unit)
        .context("Available private-state space counter overflow")?;
    let total = (value.f_blocks as u64)
        .checked_mul(unit)
        .context("Total private-state space counter overflow")?;
    Ok((available, total))
}

#[cfg(windows)]
fn available(root: &Dir, path: &Path) -> Result<(u64, u64)> {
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
    let mut total = 0u64;
    // SAFETY: path is NUL terminated; both u64 outputs are live, and the last output is optional.
    ensure!(
        unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                path.as_ptr(),
                &mut bytes,
                &mut total,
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
    Ok((bytes, total))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn free_margin_scales_with_capacity_without_weakening_exact_admission() {
        let total = 128 << 20;
        let observed = check(120 << 20, total, 64 << 20).unwrap();
        assert_eq!(observed.margin, total / 20);
        let needed = (64 << 20) + observed.margin;
        assert!(check(needed, total, 64 << 20).is_ok());
        assert!(check(needed - 1, total, 64 << 20).is_err());
        assert_eq!(check(1 << 30, 1 << 40, 1).unwrap().margin, MAX_FREE_MARGIN);
    }
    #[test]
    fn unavailable_or_overflowing_capacity_is_not_an_empty_success() {
        assert!(check(u64::MAX, 0, 0).is_err());
        assert!(check(u64::MAX, u64::MAX, u64::MAX).is_err());
    }
}
