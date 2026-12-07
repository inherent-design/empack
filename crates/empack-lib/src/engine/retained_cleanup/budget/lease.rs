//! A single private-state materialization owner spans all its blocking workers.
//! A persisted reservation is accounting, never permission to replay project effects.
use super::*;
use crate::engine::{
    io::copy_bounded, native::ObjectIdentity, publication::open_private_directory,
    staging::create_temporary,
};
use cap_fs_ext::DirExt;
use cap_std::fs::OpenOptions;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Write,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(test)]
mod tests;

const CONTROL: &str = "retention-budget-v1";
const RECORD: &str = "reservation.json";
const RECORD_BYTES: u64 = 16 << 10;
const METADATA_BYTES: u64 = 4 * RECORD_BYTES;
const METADATA_OBJECTS: u64 = 8;

fn control_point(name: &str, point: &str) {
    #[cfg(test)]
    if std::env::var("EMPACK_TEST_BUDGET_CONTROL_POINT")
        .ok()
        .as_deref()
        == Some(format!("{name}:{point}").as_str())
        && std::env::var_os("EMPACK_TEST_BUDGET_CONTROL_ROOT").is_some()
    {
        // Only the isolated library-test worker selects this fail-stop seam.
        // Production has no environment-triggered termination path.
        std::process::exit(86);
    }
    #[cfg(not(test))]
    let _ = (name, point);
}
fn write_record(directory: &Dir, name: &str, record: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(record)?;
    ensure!(
        bytes.len() as u64 <= RECORD_BYTES,
        "Storage accounting record exceeds byte limit"
    );
    let (temporary, mut file) = create_temporary(directory)?;
    let result: Result<()> = (|| {
        control_point(name, "allocated");
        file.write_all(&bytes)?;
        control_point(name, "written");
        file.sync_all()?;
        control_point(name, "synced");
        drop(file);
        directory.rename(&temporary, directory, name)?;
        sync(directory)?;
        control_point(name, "published");
        Ok(())
    })();
    if result.is_err() {
        let _ = directory.remove_file(&temporary);
    }
    result
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(in crate::engine) enum Purpose {
    Publication,
    Creation,
    SavedBuild,
    SavedImport,
    SavedSync,
    SavedInstance,
    RuntimeEvidence,
    RootAssociation,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Claim {
    schema: u32,
    root: [u8; 32],
    purpose: Purpose,
    owner: String,
    ceiling: Charge,
    namespaces: usize,
    /// Available to this caller immediately before admission; external writers can change it.
    available_space_observed: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    total_space_observed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    free_margin_bytes: Option<u64>,
}
struct Witness {
    identity: ObjectIdentity,
    digest: [u8; 32],
}
struct Inner {
    root: Dir,
    control: Dir,
    binding: [u8; 32],
    limits: Limits,
    _lock: File,
    active: AtomicBool,
    location: std::path::PathBuf,
}
pub(in crate::engine) struct Budget {
    inner: Arc<Inner>,
}
struct Lease {
    budget: Arc<Inner>,
    claim: Claim,
    witness: Witness,
    // This ownership follows the real backing, not the future which received it.
    _resources: Option<crate::engine::resources::AdmissionPermit>,
}
impl Drop for Lease {
    fn drop(&mut self) {
        // Unexpected drop leaves the durable accounting record. The kernel lock
        // remains held until every worker/backing hold releases this Arc.
        self.budget.active.store(false, Ordering::Release);
    }
}
pub(in crate::engine) struct Reservation {
    lease: Arc<Lease>,
}
#[derive(Clone)]
pub(in crate::engine) struct WorkerHold {
    _lease: Arc<Lease>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::engine) struct Reconciliation {
    schema: u32,
    root: [u8; 32],
    owner: String,
    purpose: Purpose,
    previous_ceiling: Charge,
    observed: Charge,
    /// Pending is persisted before unlink; a crash leaves an explicitly uncertain
    /// metadata outcome. Neither state authorizes payload removal or replay.
    reservation_removal: Removal,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Removal {
    Pending,
    Observed,
}
fn sync(directory: &Dir) -> Result<()> {
    #[cfg(unix)]
    native::readable_directory(directory)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = directory;
    Ok(())
}
fn control_directory(root: &Dir) -> Result<Dir> {
    let created = match root.create_dir(CONTROL) {
        Ok(()) => true,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => false,
        Err(error) => return Err(error.into()),
    };
    let directory = root.open_dir_nofollow(CONTROL)?;
    let handle = directory.try_clone()?.into_std_file();
    native::reject_reparse(&handle)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if created {
            // Linux capability handles may use O_PATH, which cannot be chmodded.
            // Reopen the same retained directory without recovering an ambient path.
            native::readable_directory(&directory)?
                .set_permissions(std::fs::Permissions::from_mode(0o700))?;
        }
        let metadata = handle.metadata()?;
        // SAFETY: geteuid has no borrowed arguments or preconditions.
        ensure!(
            metadata.uid() == unsafe { libc::geteuid() } && metadata.mode() & 0o077 == 0,
            "Storage budget control directory must be owned and private"
        );
    }
    #[cfg(windows)]
    crate::engine::windows_privacy::verify(&directory)?;
    if created {
        sync(root)?;
    }
    Ok(directory)
}
impl Budget {
    pub fn admit(
        path: &Path,
        purpose: Purpose,
        additional: Charge,
        new_namespaces: usize,
        cancel: &Cancellation,
    ) -> Result<Reservation> {
        let budget = Self::acquire(path, Limits::default())?;
        budget.reconcile_retired(cancel)?;
        budget.reserve(
            purpose,
            format!(
                "{}-{:x}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_nanos()
            ),
            additional,
            new_namespaces,
            cancel,
        )
    }
    /// Mutating execution only. Preview must use metadata observation without creating this owner.
    pub fn acquire(path: &Path, limits: Limits) -> Result<Self> {
        Self::acquire_directory(open_private_directory(path, true)?, path, limits)
    }
    /// Already-held publication roots cannot be substituted by diagnostic paths.
    /// Validate the selected directory before creating any budget coordination.
    pub fn acquire_bound(path: &Path, expected: ObjectIdentity, limits: Limits) -> Result<Self> {
        let root = open_private_directory(path, false)?;
        ensure!(
            native::directory_identity(&root)? == expected,
            "Private-state path changed; preserve both roots and inspect the selected state directory"
        );
        Self::acquire_directory(root, path, limits)
    }
    /// Cleanup must coordinate with existing writers, without creating budget
    /// state in an older store that never admitted one. Its save lock is already held.
    pub fn acquire_existing_bound(path: &Path, expected: ObjectIdentity) -> Result<Option<Self>> {
        let root = open_private_directory(path, false)?;
        ensure!(
            native::directory_identity(&root)? == expected,
            "Private-state root changed before cleanup coordination"
        );
        match root.symlink_metadata(CONTROL) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
            Ok(_) => {
                let budget = Self::acquire_directory(root, path, Limits::default())?;
                budget.inner.read_claim()?;
                budget.inner.read_report("last-reconcile.json")?;
                budget.inner.read_report("previous-reconcile.json")?;
                Ok(Some(budget))
            }
        }
    }
    fn acquire_directory(root: Dir, path: &Path, limits: Limits) -> Result<Self> {
        ensure!(
            limits.bytes > 0 && limits.objects > 0 && limits.namespaces > 0,
            "Private-state capacity limits must be finite and nonzero"
        );
        let binding = native::directory_identity(&root)?
            .persistent
            .context("Filesystem lacks persistent identity for private-state reservations")?;
        let control = control_directory(&root)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use cap_std::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match control.open_with("budget.lock", &options) {
            Ok(file) => {
                file.sync_all()?;
                sync(&control)?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        let lock = native::open_file(&control, "budget.lock")?;
        lock.try_lock()
            .context("Private-state storage is busy; wait for its current write to retire")?;
        // Only the canonical version-1 record can represent this protocol's
        // reservation. Unknown neighbors (including interrupted temporaries)
        // are preserved and charged by the complete inventory, never interpreted
        // as authority or silently deleted. Future incompatible writers must use
        // another protocol version; they are not cooperating quota participants.
        Ok(Self {
            inner: Arc::new(Inner {
                root,
                control,
                binding,
                limits,
                _lock: lock,
                active: AtomicBool::new(false),
                location: path.to_owned(),
            }),
        })
    }
    /// Reopening after a crash does not infer empty storage. The common kernel
    /// lock proves prior cooperating workers retired; their actual files are
    /// recounted before unused future allowance is discharged. No payload is removed.
    pub fn reconcile_retired(&self, cancel: &Cancellation) -> Result<Option<Reconciliation>> {
        ensure!(
            !self.inner.active.load(Ordering::Acquire),
            "A storage reservation is still owned"
        );
        let Some((claim, witness)) = self.inner.read_claim()? else {
            return Ok(None);
        };
        let inventory = inspect(&self.inner.root, self.inner.limits, cancel)?;
        let observed = inventory.total()?;
        let mut report = Reconciliation {
            schema: 1,
            root: self.inner.binding,
            owner: claim.owner,
            purpose: claim.purpose,
            previous_ceiling: claim.ceiling,
            observed,
            reservation_removal: Removal::Pending,
        };
        // Bounded current/previous bookkeeping, not an ever-growing history of raw copies.
        // A canonical prior slot is validated before replacement too; its name
        // alone cannot authorize overwriting foreign or unsupported evidence.
        self.inner.read_report("previous-reconcile.json")?;
        if let Some(previous) = self.inner.read_report("last-reconcile.json")? {
            write_record(&self.inner.control, "previous-reconcile.json", &previous)?;
        }
        write_record(&self.inner.control, "last-reconcile.json", &report)?;
        self.inner.remove_claim(&witness)?;
        report.reservation_removal = Removal::Observed;
        write_record(&self.inner.control, "last-reconcile.json", &report).context(
            "Unused reservation metadata was removed; its final acknowledgement could not be persisted. Check the retained reconciliation record before retrying",
        )?;
        Ok(Some(report))
    }
    pub fn reserve(
        &self,
        purpose: Purpose,
        owner: String,
        additional: Charge,
        new_namespaces: usize,
        cancel: &Cancellation,
    ) -> Result<Reservation> {
        ensure!(
            !owner.is_empty() && owner.len() <= 256,
            "Invalid storage reservation owner"
        );
        ensure!(
            self.inner
                .active
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok(),
            "This storage owner already has an active reservation"
        );
        let result = (|| {
            ensure!(
                self.inner.read_claim()?.is_none(),
                "Retained storage reservation requires reconciliation before a new write"
            );
            let inventory = inspect(&self.inner.root, self.inner.limits, cancel)?;
            let observed = inventory.total()?;
            let ceiling = observed.add(additional)?.add(Charge {
                bytes: METADATA_BYTES,
                objects: METADATA_OBJECTS,
            })?;
            let namespaces = inventory
                .namespaces
                .checked_add(new_namespaces)
                .context("Namespace count overflow")?;
            ensure!(
                ceiling.fits(self.inner.limits) && namespaces <= self.inner.limits.namespaces,
                "Private-state capacity exceeded: observed {} bytes/{} entries, requested {} bytes/{} entries plus bookkeeping; limits {} bytes/{} entries/{} namespaces",
                observed.bytes,
                observed.objects,
                additional.bytes,
                additional.objects,
                self.inner.limits.bytes,
                self.inner.limits.objects,
                self.inner.limits.namespaces
            );
            let space = super::space::admit(
                &self.inner.root,
                &self.inner.location,
                additional.add(Charge {
                    bytes: METADATA_BYTES,
                    objects: METADATA_OBJECTS,
                })?,
            )?;
            let claim = Claim {
                schema: 1,
                root: self.inner.binding,
                purpose,
                owner,
                ceiling,
                namespaces,
                available_space_observed: space.available,
                total_space_observed: Some(space.total),
                free_margin_bytes: Some(space.margin),
            };
            ensure!(
                serde_json::to_vec(&claim)?.len() as u64 <= RECORD_BYTES,
                "Storage reservation exceeds metadata limit"
            );
            write_record(&self.inner.control, RECORD, &claim)?;
            let (loaded, witness) = self
                .inner
                .read_claim()?
                .context("Written storage reservation disappeared")?;
            ensure!(
                loaded == claim,
                "Storage reservation changed after publication"
            );
            Ok(Reservation {
                lease: Arc::new(Lease {
                    budget: self.inner.clone(),
                    claim,
                    witness,
                    _resources: None,
                }),
            })
        })();
        if result.is_err() {
            self.inner.active.store(false, Ordering::Release);
        }
        result
    }
}
impl WorkerHold {
    pub fn check_purpose(&self, requested: Purpose) -> Result<()> {
        ensure!(
            self._lease.claim.purpose == requested || requested == Purpose::RootAssociation,
            "Storage reservation does not admit this retention purpose"
        );
        Ok(())
    }
    pub fn check_content_retention(&self) -> Result<()> {
        ensure!(
            matches!(
                self._lease.claim.purpose,
                Purpose::SavedBuild
                    | Purpose::SavedImport
                    | Purpose::SavedSync
                    | Purpose::SavedInstance
            ),
            "Storage reservation does not admit continuation content retention"
        );
        Ok(())
    }
    /// An opaque in-process hold can be reused only by the same private root.
    /// It supplies accounting lifetime, never permission to publish source files.
    pub fn check_root(&self, directory: &Dir) -> Result<()> {
        ensure!(
            native::directory_identity(directory)?.persistent == Some(self._lease.budget.binding),
            "Storage reservation belongs to another private-state root"
        );
        Ok(())
    }
}
impl Reservation {
    /// Transfer the admitted native-handle lifetime before distributing worker holds.
    pub fn retain_resources(
        &mut self,
        permit: crate::engine::resources::AdmissionPermit,
    ) -> Result<()> {
        let lease = Arc::get_mut(&mut self.lease)
            .context("Cannot transfer storage admission after sharing its backing")?;
        ensure!(
            lease._resources.is_none(),
            "Storage admission was already transferred"
        );
        lease._resources = Some(permit);
        Ok(())
    }
    /// A concrete hold must enter every writer before spawning its blocking work.
    pub fn hold(&self) -> WorkerHold {
        WorkerHold {
            _lease: self.lease.clone(),
        }
    }
    pub fn finish(self) -> Result<()> {
        ensure!(
            Arc::strong_count(&self.lease) == 1,
            "Storage reservation still has worker or backing holds; do not release it before retirement"
        );
        let inventory = inspect(
            &self.lease.budget.root,
            self.lease.budget.limits,
            &Cancellation::default(),
        )?;
        let actual = inventory.total()?;
        ensure!(
            actual.bytes <= self.lease.claim.ceiling.bytes
                && actual.objects <= self.lease.claim.ceiling.objects
                && inventory.namespaces <= self.lease.claim.namespaces,
            "Private-state write exceeded its admitted reservation: observed {} bytes/{} entries/{} namespaces; admitted {} bytes/{} entries/{} namespaces. Retain the record for inspection",
            actual.bytes,
            actual.objects,
            inventory.namespaces,
            self.lease.claim.ceiling.bytes,
            self.lease.claim.ceiling.objects,
            self.lease.claim.namespaces
        );
        self.lease.budget.remove_claim(&self.lease.witness)
    }
}
impl Inner {
    fn read_claim(&self) -> Result<Option<(Claim, Witness)>> {
        let mut file = match native::open_file(&self.control, RECORD) {
            Ok(file) => file,
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let identity = native::identity(&file)?;
        let mut bytes = Vec::new();
        copy_bounded(
            &mut file,
            &mut bytes,
            RECORD_BYTES,
            &Cancellation::default(),
        )?;
        let claim: Claim =
            serde_json::from_slice(&bytes).context("Unsupported or corrupt storage reservation")?;
        ensure!(
            claim.schema == 1
                && claim.root == self.binding
                && !claim.owner.is_empty()
                && claim.owner.len() <= 256,
            "Unsupported or foreign storage reservation"
        );
        ensure!(
            native::identity(&file)? == identity,
            "Storage reservation changed during inspection"
        );
        Ok(Some((
            claim,
            Witness {
                identity,
                digest: Sha256::digest(&bytes).into(),
            },
        )))
    }
    fn remove_claim(&self, expected: &Witness) -> Result<()> {
        let (_, current) = self
            .read_claim()?
            .context("Storage reservation disappeared")?;
        ensure!(
            current.identity == expected.identity && current.digest == expected.digest,
            "Storage reservation changed; preserve it for inspection"
        );
        self.control.remove_file(RECORD)?;
        sync(&self.control)?;
        control_point(RECORD, "removed");
        Ok(())
    }
    fn read_report(&self, name: &str) -> Result<Option<Reconciliation>> {
        let mut file = match native::open_file(&self.control, name) {
            Ok(file) => file,
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        copy_bounded(
            &mut file,
            &mut bytes,
            RECORD_BYTES,
            &Cancellation::default(),
        )?;
        let report: Reconciliation = serde_json::from_slice(&bytes)?;
        ensure!(
            report.schema == 1 && report.root == self.binding,
            "Unsupported or foreign storage reconciliation"
        );
        Ok(Some(report))
    }
}
