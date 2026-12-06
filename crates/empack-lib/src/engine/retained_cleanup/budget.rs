//! Persistent private-state accounting. This is not an OS-wide disk quota.
//! Mutating admission will hold common native coordination; metadata inspection
//! alone is an observation and never supplies publication or deletion authority.
use crate::application::process_runtime::Cancellation;
use crate::engine::native;
use anyhow::{Context, Result, ensure};
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt, OpenOptionsMaybeDirExt};
use cap_std::fs::{Dir, DirEntry, OpenOptions};
use serde::{Deserialize, Serialize};

mod lease;
mod space;
pub(in crate::engine) use lease::{Budget, Purpose, Reservation, WorkerHold};

#[derive(Debug, Clone, Copy)]
pub(in crate::engine) struct Limits {
    pub bytes: u64,
    pub objects: u64,
    pub namespaces: usize,
    pub scan_entries: u64,
    pub depth: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            bytes: 32 << 30,
            objects: 250_000,
            namespaces: 16_384,
            scan_entries: 1_000_000,
            depth: 8,
        }
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::engine) struct Charge {
    /// Logical lengths. Physical allocation, sharing and available space are separate observations.
    pub bytes: u64,
    /// Directories, regular files, symlinks and opaque leaf nodes all consume entries.
    pub objects: u64,
}
impl Charge {
    pub fn add(self, other: Self) -> Result<Self> {
        Ok(Self {
            bytes: self
                .bytes
                .checked_add(other.bytes)
                .context("Private-state byte accounting overflow")?,
            objects: self
                .objects
                .checked_add(other.objects)
                .context("Private-state entry accounting overflow")?,
        })
    }
    pub fn fits(self, limits: Limits) -> bool {
        self.bytes <= limits.bytes && self.objects <= limits.objects
    }
}
/// A common owner needs only aggregate charges and the namespace count. Do not
/// retain every filename in memory merely to admit a bounded metadata scan.
#[derive(Debug, Default)]
pub(in crate::engine) struct Inventory {
    pub namespaces: usize,
    charge: Charge,
}
impl Inventory {
    pub fn total(&self) -> Result<Charge> {
        Ok(self.charge)
    }
}

/// Inspect metadata through directory capabilities. Never follow a symlink or
/// read a payload body. The caller must retain writer coordination before using
/// the observations for admission; unrelated/legacy writers are not made safe by a scan.
pub(in crate::engine) fn inspect(
    root: &Dir,
    limits: Limits,
    cancel: &Cancellation,
) -> Result<Inventory> {
    let mut inventory = Inventory::default();
    let mut scanned = 0;
    for entry in root.entries()? {
        cancel.check()?;
        let entry = entry?;
        let charge = entry_charge(entry, 0, limits, cancel, &mut scanned)?;
        inventory.namespaces = inventory
            .namespaces
            .checked_add(1)
            .context("Namespace count overflow")?;
        inventory.charge = inventory.charge.add(charge)?;
    }
    Ok(inventory)
}
fn entry_charge(
    entry: DirEntry,
    depth: usize,
    limits: Limits,
    cancel: &Cancellation,
    scanned: &mut u64,
) -> Result<Charge> {
    cancel.check()?;
    *scanned = scanned
        .checked_add(1)
        .context("Private-state scan counter overflow")?;
    ensure!(
        *scanned <= limits.scan_entries,
        "Private-state inventory is incomplete: scan entry limit reached"
    );
    // DirEntry metadata is no-follow. Its native parent capability belongs to
    // the iterator; no ambient path or retained list of names is needed.
    let metadata = entry.metadata()?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Ok(Charge {
            bytes: metadata.len(),
            objects: 1,
        });
    }
    ensure!(
        depth < limits.depth,
        "Private-state inventory is incomplete: depth limit reached at {:?}",
        entry.file_name()
    );
    let mut options = OpenOptions::new();
    options
        .read(true)
        .follow(FollowSymlinks::No)
        .maybe_dir(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = entry.open_with(&options)?.into_std();
    native::reject_reparse(&file)?;
    ensure!(
        file.metadata()?.is_dir(),
        "Inventory directory changed type"
    );
    let directory = Dir::from_std_file(file);
    let entries = directory.entries()?;
    // Only the iterator's native capability remains through recursion. Keeping
    // a second directory handle at every level would exceed the admitted limit.
    drop(directory);
    drop(entry);
    let mut charge = Charge {
        bytes: 0,
        objects: 1,
    };
    for entry in entries {
        let entry = entry?;
        charge = charge.add(entry_charge(entry, depth + 1, limits, cancel, scanned)?)?;
    }
    Ok(charge)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::publication::open_private_directory;
    use std::fs;
    #[test]
    fn metadata_inventory_counts_every_namespace_and_never_reads_payloads() {
        let scratch = tempfile::tempdir().unwrap();
        // The production opener creates a new private child; it must not repair
        // permissive permissions on an existing directory supplied by a caller.
        let root = scratch.path().join("private");
        let directory = open_private_directory(&root, true).unwrap();
        fs::create_dir_all(root.join("project-a/op-1")).unwrap();
        fs::write(root.join("project-a/op-1/after-0"), b"payload").unwrap();
        fs::create_dir(root.join("pending-content")).unwrap();
        fs::write(root.join("pending-content/content.blob"), b"retained").unwrap();
        fs::write(root.join("unknown-note"), b"opaque").unwrap();
        let before = crate::test_support::file_bytes(&root);
        let inventory = inspect(&directory, Limits::default(), &Cancellation::default()).unwrap();
        assert_eq!(inventory.namespaces, 3);
        assert_eq!(
            inventory.total().unwrap(),
            Charge {
                bytes: 21,
                objects: 6
            }
        );
        assert_eq!(crate::test_support::file_bytes(&root), before);
    }
    #[test]
    fn incomplete_or_cancelled_inventory_cannot_be_reported_as_empty_capacity() {
        let scratch = tempfile::tempdir().unwrap();
        // The production opener creates a new private child; it must not repair
        // permissive permissions on an existing directory supplied by a caller.
        let root = scratch.path().join("private");
        let directory = open_private_directory(&root, true).unwrap();
        fs::create_dir_all(root.join("a/b/c")).unwrap();
        fs::write(root.join("a/b/c/value"), b"keep").unwrap();
        for limits in [
            Limits {
                scan_entries: 2,
                ..Limits::default()
            },
            Limits {
                depth: 1,
                ..Limits::default()
            },
        ] {
            assert!(inspect(&directory, limits, &Cancellation::default()).is_err());
        }
        let cancel = Cancellation::default();
        cancel.cancel();
        assert!(inspect(&directory, Limits::default(), &cancel).is_err());
        assert_eq!(fs::read(root.join("a/b/c/value")).unwrap(), b"keep");
    }
    #[test]
    fn capacity_accounting_refuses_overflow_and_finite_limit_exhaustion() {
        assert!(
            Charge {
                bytes: u64::MAX,
                objects: 0
            }
            .add(Charge {
                bytes: 1,
                objects: 0
            })
            .is_err()
        );
        assert!(
            Charge {
                bytes: 0,
                objects: u64::MAX
            }
            .add(Charge {
                bytes: 0,
                objects: 1
            })
            .is_err()
        );
        let limits = Limits {
            bytes: 5,
            objects: 2,
            ..Limits::default()
        };
        assert!(
            Charge {
                bytes: 5,
                objects: 2
            }
            .fits(limits)
        );
        assert!(
            !Charge {
                bytes: 6,
                objects: 2
            }
            .fits(limits)
        );
        assert!(
            !Charge {
                bytes: 5,
                objects: 3
            }
            .fits(limits)
        );
    }
    #[cfg(unix)]
    #[test]
    fn symlink_targets_remain_outside_the_private_state_inventory() {
        let scratch = tempfile::tempdir().unwrap();
        // The production opener creates a new private child; it must not repair
        // permissive permissions on an existing directory supplied by a caller.
        let root = scratch.path().join("private");
        let directory = open_private_directory(&root, true).unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(
            outside.path().join("user-data"),
            b"never account external bytes",
        )
        .unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("foreign-link")).unwrap();
        let before = crate::test_support::file_bytes(outside.path());
        let inventory = inspect(&directory, Limits::default(), &Cancellation::default()).unwrap();
        assert_eq!(inventory.total().unwrap().objects, 1);
        assert_eq!(
            inventory.total().unwrap().bytes,
            fs::symlink_metadata(root.join("foreign-link"))
                .unwrap()
                .len()
        );
        assert_eq!(crate::test_support::file_bytes(outside.path()), before);
    }
}
