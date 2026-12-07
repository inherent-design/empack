//! File publication with durable host-private recovery data. No installer is replayed.
use super::{
    io::copy_bounded,
    layout::{CollisionIndex, ProjectLayout},
    native::{self, ObjectIdentity},
    snapshot::{FileObservation, Observation, ProjectReadRoot, SnapshotLimits, observe_file},
    staging::create_temporary,
    verification::{VerifiedFileChange, content},
};
use crate::application::process_runtime::Cancellation;
use anyhow::{Context, Result, ensure};
use cap_fs_ext::DirExt;
use cap_std::fs::{Dir, OpenOptions};
use empack_core::{
    files::{FileChange, FileContent},
    path::{PathSyntax, PortableRelPath},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const JOURNAL_SCHEMA: u32 = 6;
const LEGACY_JOURNAL_SCHEMA: u32 = 5;
mod journal_identity;
use journal_identity::JournalBinding;
mod creation;
mod payload_cleanup;
mod recovery;
mod retention;
mod storage_budget;
pub use payload_cleanup::{PreparedPayloadRetirement, RetiredPublicationPayloads};
mod root_state;
pub use creation::{PreparedCreationRecovery, PreparedRootCreation};
pub use recovery::{PreparedRecovery, RecoveryAction, RecoveryKind, RecoveryStatus};
pub use root_state::UnassociatedState;
const JOURNAL_LIMIT: u64 = 16 * 1024 * 1024;
static NEXT_OPERATION: AtomicU64 = AtomicU64::new(0);

/// Private host state is separate from project data and evictable download caches.
pub(crate) struct Publisher {
    host: Dir,
    // Diagnostic coordinates only; all publication continues through `host`.
    location: std::path::PathBuf,
    storage: Option<super::retained_cleanup::budget::WorkerHold>,
}

/// Read-only coordinates for recovery presentation, never publication authority.
#[derive(Clone, Debug, thiserror::Error)]
#[error("Recovery context retained")]
pub(crate) struct RecoveryLocation {
    pub(crate) project: std::path::PathBuf,
    pub(crate) state: std::path::PathBuf,
}
impl RecoveryLocation {
    pub(crate) fn attach(&self, error: anyhow::Error) -> anyhow::Error {
        if error.is::<Self>() {
            error
        } else {
            error.context(self.clone())
        }
    }
}
/// Read-only journal access for snapshot preparation. It cannot create or recover state.
#[derive(Clone)]
pub struct RecoveryReader {
    host_state: std::path::PathBuf,
}
/// A shared OS lock when an existing publication coordination file is present.
pub(super) struct ProjectReadGuard {
    _lock: Option<File>,
}
/// One managed process owns execution while its shared publication lock prevents mutation.
pub(super) struct InstanceRunLease {
    _run: File,
    _publication: File,
    state: Dir,
    marker: Option<Vec<u8>>,
    host_state: std::path::PathBuf,
    host_binding: ObjectIdentity,
}
mod instance_runtime;
pub(super) use instance_runtime::PendingRuntime;
impl RecoveryReader {
    pub fn new(host_state: std::path::PathBuf) -> Self {
        Self { host_state }
    }
    pub(super) fn bound_root_key(&self, root: &ProjectReadRoot) -> Result<String> {
        root.check_binding()?;
        match Publisher::open_existing(&self.host_state)? {
            Some(publisher) => publisher.bound_root_key(root),
            None => root_key(root),
        }
    }
    /// Presence means active or unconfirmed ownership, never proof that a process is retired.
    pub(super) fn has_runtime_evidence(&self, root: &ProjectReadRoot) -> Result<bool> {
        match Publisher::open_existing(&self.host_state)? {
            Some(publisher) => Ok(publisher.observe_runtime(root)?.is_some()),
            None => Ok(false),
        }
    }
    pub(super) fn enter(&self, root: &ProjectReadRoot) -> Result<ProjectReadGuard> {
        let Some(publisher) = Publisher::open_existing(&self.host_state)? else {
            return Ok(ProjectReadGuard { _lock: None });
        };
        root.check_binding()?;
        let Some(state) = publisher.find_project_state(root)? else {
            return Ok(ProjectReadGuard { _lock: None });
        };
        let file = match native::open_file(&state, "operation.lock") {
            Ok(value) => Some(value),
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
            {
                None
            }
            Err(error) => return Err(error),
        };
        if let Some(file) = &file {
            file.try_lock_shared()
                .context("Project publication is busy")?;
        }
        // Inspect after acquiring coordination; corrupt and hot journals both prevent ordinary reads.
        if publisher.recovery_required(root)? {
            return Err(RecoveryLocation {
                project: root.selected().into(),
                state: self.host_state.clone(),
            }
            .attach(anyhow::anyhow!(
                "Project requires publication recovery before ordinary reads"
            )));
        }
        Ok(ProjectReadGuard { _lock: file })
    }
}
/// Structured error context: durable publication may have started for this operation.
#[derive(Debug, thiserror::Error)]
#[error("Publication recovery required for {operation}")]
pub struct RecoveryRequired {
    pub operation: String,
}

/// Whether the receipt describes publication or restoration of an interrupted operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublicationDisposition {
    Published,
    Restored,
}

/// This invocation's staging-retirement observation, separate from the durable
/// publication result. Pending retirement must never invite replay of the write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum PayloadRetirement {
    Retired,
    Pending {
        diagnostic: String,
        /// Successful unlinks observed in this invocation; not a power-loss guarantee.
        removed_files: u64,
        /// Logical lengths, not exclusive physical space recovered.
        removed_bytes: u64,
    },
}

/// Durable state reached by a publication attempt. Errors after intent persistence require recovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicationReceipt {
    pub disposition: PublicationDisposition,
    pub operation: String,
    pub changed_files: usize,
    /// Unix directory synchronization was performed. Windows reports file synchronization only.
    pub directory_synced: bool,
    /// Native POSIX executable bits were observable and checked on this platform.
    pub executable_bits_verified: bool,
    /// None on older receipts and directory creation, which has no recovery-copy set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_retirement: Option<PayloadRetirement>,
    /// Publication succeeded, but its accounting acknowledgement requires inspection.
    /// This must never be presented as permission to replay publication.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_accounting_pending: Option<String>,
}
impl PublicationReceipt {
    pub fn retirement_warning(&self) -> Option<&str> {
        match &self.payload_retirement {
            Some(PayloadRetirement::Pending { diagnostic, .. }) => Some(diagnostic),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationPoint {
    RecoveryDataDurable,
    CreationIndexDurable,
    IntentDurable,
    SiblingWritten,
    SiblingSynced,
    TargetChanged,
    DirectorySynced,
    ProgressDurable,
    Verified,
    Committed,
    RecoveryImageVerified,
    RecoveryImageRetired,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    volume: u64,
    object: [u8; 16],
    created: Option<(u64, u32)>,
}
impl From<ObjectIdentity> for Binding {
    fn from(value: ObjectIdentity) -> Self {
        Self {
            volume: value.volume,
            object: value.object.to_le_bytes(),
            created: value.created,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fingerprint {
    sha256: [u8; 32],
    bytes: u64,
    readonly: bool,
    executable: bool,
}
impl From<&FileContent> for Fingerprint {
    fn from(value: &FileContent) -> Self {
        Self {
            sha256: *value.content.bytes(),
            bytes: value.bytes,
            readonly: value.permissions.readonly,
            executable: value.permissions.executable,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    target: String,
    before: Option<Fingerprint>,
    before_object: Option<JournalBinding>,
    after: Option<Fingerprint>,
    sibling: Option<String>,
    unix_mode: Option<u32>,
    applied: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    schema: u32,
    root: JournalBinding,
    operation: String,
    changes: Vec<Change>,
    groups: Vec<JournalCapture>,
    expected: BTreeMap<String, Fingerprint>,
    restoring: bool,
    retained_files: BTreeSet<String>,
    /// Original image provenance survives shrinking/reindexing a restoration plan.
    /// Absent only on supported schema-5 input; absence is not deletion authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retained_images: Option<BTreeMap<String, Fingerprint>>,
    committed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JournalCapture {
    scopes: Vec<String>,
    limits: SnapshotLimits,
    filter: Option<super::source::CaptureFilter>,
}

impl Publisher {
    /// Acquire only during authorized execution, never during a preview.
    pub(super) fn lease_instance(&self, root: &ProjectReadRoot) -> Result<InstanceRunLease> {
        if let Some(owner) = self.admit_storage(
            super::retained_cleanup::budget::Purpose::RuntimeEvidence,
            storage_budget::metadata_charge(),
            2, // Project slot plus an association staging file outside that slot.
            &Cancellation::default(),
        )? {
            return owner.metadata(|publisher| publisher.lease_instance(root));
        }
        let state = self.project_state(root)?;
        let run = lock_file(&state, "instance-run.lock")?;
        run.try_lock().context("Instance is already running")?;
        let publication = lock_file(&state, "operation.lock")?;
        publication
            .try_lock_shared()
            .context("Instance publication is busy")?;
        ensure!(
            !self.recovery_required(root)?,
            "Instance requires publication recovery before launch"
        );
        instance_runtime::ensure_stopped(&state)?;
        root.check_binding()?;
        Ok(InstanceRunLease {
            state,
            marker: None,
            _run: run,
            _publication: publication,
            host_state: self.location.clone(),
            host_binding: native::directory_identity(&self.host)?,
        })
    }

    /// The composition root supplies trusted host state, never an imported project directory.
    pub fn open(host_state: &Path) -> Result<Self> {
        Self::open_impl(host_state, true)
    }

    fn open_impl(host_state: &Path, create: bool) -> Result<Self> {
        Ok(Self {
            host: open_private_directory(host_state, create)?,
            location: std::path::absolute(host_state).unwrap_or_else(|_| host_state.into()),
            storage: None,
        })
    }

    fn locate_recovery(&self, project: &Path, error: anyhow::Error) -> anyhow::Error {
        if error.is::<RecoveryRequired>() {
            RecoveryLocation {
                project: project.into(),
                state: self.location.clone(),
            }
            .attach(error)
        } else {
            error
        }
    }

    /// Open already-created private state without creating directories during preview.
    pub fn open_existing(host_state: &Path) -> Result<Option<Self>> {
        match Self::open_impl(host_state, false) {
            Ok(publisher) => Ok(Some(publisher)),
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// Report unfinished publication before allowing ordinary project reads or planning.
    pub fn recovery_required(&self, root: &ProjectReadRoot) -> Result<bool> {
        root.check_binding()?;
        let Some(directory) = self.find_project_state(root)? else {
            return Ok(false);
        };
        native::reject_reparse(&directory.try_clone()?.into_std_file())?;
        let journal = load_journal(&directory)?;
        if let Some(journal) = &journal {
            validate_journal(journal, root)?;
        }
        let creation_pending = creation::requires_root_recovery(&directory, root)?;
        Ok(creation_pending || journal.is_some_and(|journal| !journal.committed))
    }

    pub fn publish(
        &self,
        root: &ProjectReadRoot,
        verified: VerifiedFileChange,
        cancel: &Cancellation,
    ) -> Result<PublicationReceipt> {
        self.publish_with_hook(root, verified, cancel, &mut |_| Ok(()))
            .map_err(|error| self.locate_recovery(root.selected(), error))
    }

    #[cfg(test)]
    pub(super) fn publish_test_change(
        &self,
        root: &ProjectReadRoot,
        verified: VerifiedFileChange,
        cancel: &Cancellation,
        hook: &mut dyn FnMut(PublicationPoint) -> Result<()>,
    ) -> Result<PublicationReceipt> {
        self.publish_with_hook(root, verified, cancel, hook)
    }

    fn publish_with_hook(
        &self,
        root: &ProjectReadRoot,
        verified: VerifiedFileChange,
        cancel: &Cancellation,
        hook: &mut dyn FnMut(PublicationPoint) -> Result<()>,
    ) -> Result<PublicationReceipt> {
        // Unsupported durable evidence must refuse before even accounting metadata
        // is created. Revalidate again inside the admitted native write below.
        JournalBinding::capture(root.binding)?;
        for change in verified.plan().changes() {
            let path = ProjectLayout::path(change.target())?;
            if let Some(Observation::File(file)) = verified.base().entries().get(&path) {
                JournalBinding::capture(file.object)?;
            }
        }
        if let Some(owner) = self.admit_storage(
            super::retained_cleanup::budget::Purpose::Publication,
            storage_budget::publication_charge(verified.plan())?,
            2, // Project slot plus a transient root-association staging namespace.
            cancel,
        )? {
            return owner.publication(|publisher| {
                publisher.publish_with_hook(root, verified, cancel, hook)
            });
        }
        let (plan, mut stage, base) = verified.into_parts();
        // Admit durable evidence before creating coordination or retention state.
        let root_binding = JournalBinding::capture(root.binding)?;
        for change in plan.changes() {
            let path = ProjectLayout::path(change.target())?;
            if let Some(Observation::File(file)) = base.entries().get(&path) {
                JournalBinding::capture(file.object)?;
            }
        }
        let state = self.project_state(root)?;
        let _lock = lock(&state)?;
        ensure!(
            !creation::requires_root_recovery(&state, root)?,
            "Project requires creation recovery"
        );
        if let Some(journal) = load_journal(&state)? {
            validate_journal(&journal, root)?;
            ensure!(journal.committed, "Project requires publication recovery");
            retention::reclaim(&state, &journal.operation, &journal.retained_files)?;
        }
        retention::reclaim_preparation(&state, root)?;
        root.revalidate(&base, cancel)?;
        let operation = format!(
            "op-{:x}-{:x}-{:x}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
            std::process::id(),
            NEXT_OPERATION.fetch_add(1, Ordering::Relaxed)
        );
        let owned_files = plan
            .changes()
            .iter()
            .enumerate()
            .flat_map(|(index, _)| {
                [
                    format!("before-{index}"),
                    format!("after-{index}"),
                    format!("restore-{index}"),
                ]
            })
            .collect();
        retention::record_preparation(&state, root, &operation, owned_files)?;
        state.create_dir(&operation)?;
        let retained = state.open_dir_nofollow(&operation)?;
        private_directory(&retained)?;
        sync_directory(&state)?;
        let mut changes = Vec::new();
        let mut retained_files = BTreeSet::new();
        for (index, change) in plan.changes().iter().enumerate() {
            cancel.check()?;
            let path = ProjectLayout::path(change.target())?;
            let old = match base.entries().get(&path) {
                Some(Observation::File(file)) => Some(file),
                _ => None,
            };
            if let Some(old) = old {
                let (parent, leaf) = native::parent(&root.directory, &path)?;
                let mut file = native::open_file(&parent, &leaf)?;
                ensure!(
                    native::identity(&file)? == old.object,
                    "Original changed before retaining recovery data"
                );
                let mut before = new_retained_file(&retained, &format!("before-{index}"))?;
                let (digest, bytes) = copy_bounded(&mut file, &mut before, old.bytes, cancel)?;
                ensure!(
                    digest == old.content && bytes == old.bytes,
                    "Original changed while retaining recovery data"
                );
                before.sync_all()?;
                retained_files.insert(format!("before-{index}"));
            }
            let after = match change {
                FileChange::Replace { after, .. } => Some(Fingerprint::from(after)),
                FileChange::Remove { .. } => None,
            };
            if after.is_some() {
                let mut file = new_retained_file(&retained, &format!("after-{index}"))?;
                stage.copy_verified(&path, &mut file, cancel)?;
                file.sync_all()?;
                retained_files.insert(format!("after-{index}"));
            }
            changes.push(Change {
                target: path.as_str().to_owned(),
                sibling: after
                    .as_ref()
                    .map(|_| format!(".empack-publish-{operation}-{index}")),
                before: old.map(|value| Fingerprint::from(&content(value))),
                before_object: old
                    .map(|value| JournalBinding::capture(value.object))
                    .transpose()?,
                after,
                #[cfg(unix)]
                unix_mode: old.map(|value| value.mode & 0o777),
                #[cfg(not(unix))]
                unix_mode: None,
                applied: false,
            });
        }
        for index in 0..changes.len() {
            retained_files.insert(format!("restore-{index}"));
        }
        sync_directory(&retained)?;
        hook(PublicationPoint::RecoveryDataDurable)?;
        root.revalidate(&base, cancel)?;
        // The read set can be broader than the write footprint (for example, local
        // sources outside pack/ during an artifact-only build). Retain their postconditions
        // in the journal without giving them a replacement or removal action.
        let mut expected: BTreeMap<_, _> = base
            .entries()
            .iter()
            .filter_map(|(path, observation)| {
                if let Observation::File(file) = observation {
                    Some((path.as_str().to_owned(), Fingerprint::from(&content(file))))
                } else {
                    None
                }
            })
            .collect();
        for change in plan.changes() {
            if matches!(change, FileChange::Remove { .. }) {
                expected.remove(ProjectLayout::path(change.target())?.as_str());
            }
        }
        for (target, file) in plan.expected() {
            expected.insert(
                ProjectLayout::path(target)?.as_str().to_owned(),
                Fingerprint::from(file),
            );
        }
        let mut journal = Journal {
            schema: JOURNAL_SCHEMA,
            root: root_binding,
            operation,
            retained_images: Some(retention::forward_images(&changes)),
            changes,
            groups: base
                .groups()
                .map(|group| JournalCapture {
                    scopes: group
                        .scopes
                        .iter()
                        .map(|path| path.as_str().to_owned())
                        .collect(),
                    limits: group.limits,
                    filter: group.filter.clone(),
                })
                .collect(),
            expected,
            restoring: false,
            retained_files,
            committed: false,
        };
        validate_journal(&journal, root)?;
        for change in &journal.changes {
            if let Some(sibling) = &change.sibling {
                let path = PortableRelPath::parse(&change.target, PathSyntax::ProjectContent)?;
                match native::parent(&root.directory, &path) {
                    Ok((parent, _)) => match parent.symlink_metadata(sibling) {
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        Err(error) => return Err(error.into()),
                        Ok(_) => anyhow::bail!("Publication scratch destination is occupied"),
                    },
                    Err(error)
                        if error
                            .downcast_ref::<std::io::Error>()
                            .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        // From this point cancellation is deferred to a recoverable boundary.
        write_journal(&state, &journal).with_context(|| RecoveryRequired {
            operation: journal.operation.clone(),
        })?;
        hook(PublicationPoint::IntentDurable).with_context(|| RecoveryRequired {
            operation: journal.operation.clone(),
        })?;
        self.finish(root, &state, &retained, &mut journal, hook)
            .with_context(|| RecoveryRequired {
                operation: journal.operation.clone(),
            })
    }

    /// Roll forward retained verified bytes. Conflicting external edits are never overwritten.
    #[cfg(test)]
    pub fn recover(&self, root: &ProjectReadRoot) -> Result<PublicationReceipt> {
        self.recover_checked(root, None)
    }
    fn recover_checked(
        &self,
        root: &ProjectReadRoot,
        expected: Option<&PreparedRecovery>,
    ) -> Result<PublicationReceipt> {
        if self.storage.is_none() {
            self.recovery_storage_charge(root)?;
        }
        if let Some(owner) = self.admit_storage_measuring(
            super::retained_cleanup::budget::Purpose::Publication,
            0,
            &Cancellation::default(),
            || self.recovery_storage_charge(root),
        )? {
            return owner.publication(|publisher| publisher.recover_checked(root, expected));
        }
        let state = self.project_state(root)?;
        let _lock = lock(&state)?;
        let mut journal = load_journal(&state)?.context("No publication journal exists")?;
        validate_journal(&journal, root)?;
        if let Some(expected) = expected {
            expected.check(root, &journal)?;
        }
        if journal.committed {
            let mut receipt = receipt(&journal);
            receipt.payload_retirement = Some(retention::settle_payloads(
                &state,
                &journal,
                &mut |_| Ok(()),
            ));
            return Ok(receipt);
        }
        let retained = state.open_dir_nofollow(&journal.operation)?;
        native::reject_reparse(&retained.try_clone()?.into_std_file())?;
        self.finish(root, &state, &retained, &mut journal, &mut |_| Ok(()))
            .with_context(|| RecoveryRequired {
                operation: journal.operation.clone(),
            })
    }

    /// Restore only the journal's own applied files; unrelated edits remain conflicts.
    /// The inverse operation is persisted before its first replacement and can itself resume.
    #[cfg(test)]
    pub fn restore_before_images(&self, root: &ProjectReadRoot) -> Result<PublicationReceipt> {
        self.restore_with_hook(root, &mut |_| Ok(()))
    }

    #[cfg(test)]
    fn restore_with_hook(
        &self,
        root: &ProjectReadRoot,
        hook: &mut dyn FnMut(PublicationPoint) -> Result<()>,
    ) -> Result<PublicationReceipt> {
        self.restore_checked(root, None, hook)
    }
    fn restore_checked(
        &self,
        root: &ProjectReadRoot,
        expected: Option<&PreparedRecovery>,
        hook: &mut dyn FnMut(PublicationPoint) -> Result<()>,
    ) -> Result<PublicationReceipt> {
        if self.storage.is_none() {
            self.recovery_storage_charge(root)?;
        }
        if let Some(owner) = self.admit_storage_measuring(
            super::retained_cleanup::budget::Purpose::Publication,
            0,
            &Cancellation::default(),
            || self.recovery_storage_charge(root),
        )? {
            return owner.publication(|publisher| publisher.restore_checked(root, expected, hook));
        }
        let state = self.project_state(root)?;
        let _lock = lock(&state)?;
        let mut journal = load_journal(&state)?.context("No publication journal exists")?;
        validate_journal(&journal, root)?;
        if let Some(expected) = expected {
            expected.check(root, &journal)?;
        }
        if journal.committed {
            ensure!(
                journal.restoring,
                "A committed publication requires a newly planned rollback"
            );
            let mut receipt = receipt(&journal);
            receipt.payload_retirement = Some(retention::settle_payloads(&state, &journal, hook));
            return Ok(receipt);
        }
        let retained = state.open_dir_nofollow(&journal.operation)?;
        native::reject_reparse(&retained.try_clone()?.into_std_file())?;
        if !journal.restoring {
            // Restoring a corrupt pending candidate needs before-images, not valid after-images.
            preflight_recovery(root, &retained, &journal, false)?;
            discard_recovery_siblings(root, &journal)?;
            let mut inverse = Vec::new();
            let mut expected = journal.expected.clone();
            // Approved restoration may reduce the plan to only the entered changes.
            // Preserve the original indices before rewriting it, including schema 5.
            let mut retained_images = journal
                .retained_images
                .clone()
                .unwrap_or_else(|| retention::forward_images(&journal.changes));
            for (index, change) in journal.changes.iter().enumerate() {
                match &change.before {
                    Some(before) => {
                        expected.insert(change.target.clone(), before.clone());
                    }
                    None => {
                        expected.remove(&change.target);
                    }
                }
                let path = PortableRelPath::parse(&change.target, PathSyntax::ProjectContent)?;
                let actual = current_file(root, &path, change)?;
                let fingerprint = actual
                    .as_ref()
                    .map(|file| Fingerprint::from(&content(file)));
                if fingerprints_match(fingerprint.as_ref(), change.before.as_ref()) {
                    continue;
                }
                ensure!(
                    fingerprints_match(fingerprint.as_ref(), change.after.as_ref()),
                    "Restoration conflict at {}",
                    change.target
                );
                let inverse_index = inverse.len();
                if let Some(before) = &change.before {
                    let name = format!("restore-{inverse_index}");
                    let mut source = native::open_file(&retained, &format!("before-{index}"))?;
                    // An earlier preparation may have stopped before changing journal direction.
                    discard_sibling(&retained, &name)?;
                    let mut candidate = new_retained_file(&retained, &name)?;
                    copy_verified_image(
                        &mut source,
                        &mut candidate,
                        before,
                        "Before-image is corrupt",
                        &Cancellation::default(),
                    )?;
                    // The copy is reverified after approval, even when preparation
                    // already read the image. It cannot turn a stale preview into authority.
                    candidate.sync_all()?;
                    retained_images.insert(name.clone(), before.clone());
                    journal.retained_files.insert(name);
                }
                inverse.push(Change {
                    target: change.target.clone(),
                    before: fingerprint,
                    before_object: actual
                        .as_ref()
                        .map(|file| JournalBinding::capture(file.object))
                        .transpose()?,
                    after: change.before.clone(),
                    sibling: change
                        .before
                        .as_ref()
                        .map(|_| format!(".empack-publish-{}-{inverse_index}", journal.operation)),
                    unix_mode: change.unix_mode,
                    applied: false,
                });
            }
            sync_directory(&retained)?;
            journal.changes = inverse;
            journal.expected = expected;
            journal.restoring = true;
            journal.schema = JOURNAL_SCHEMA;
            journal.retained_images = Some(retained_images);
            validate_journal(&journal, root)?;
            write_journal(&state, &journal)?;
            hook(PublicationPoint::IntentDurable)?;
        }
        self.finish(root, &state, &retained, &mut journal, hook)
            .with_context(|| RecoveryRequired {
                operation: journal.operation.clone(),
            })
    }

    /// Reclaim only files named by a committed host journal; the durable receipt remains.
    #[cfg(test)]
    pub fn reclaim_committed(&self, root: &ProjectReadRoot) -> Result<u64> {
        let state = self.project_state(root)?;
        let _lock = lock(&state)?;
        let journal = load_journal(&state)?.context("No publication journal exists")?;
        validate_journal(&journal, root)?;
        ensure!(
            journal.committed,
            "Active recovery data cannot be reclaimed"
        );
        let bytes = retention::reclaim(&state, &journal.operation, &journal.retained_files)?;
        retention::reclaim_preparation(&state, root)?;
        Ok(bytes)
    }

    fn finish(
        &self,
        root: &ProjectReadRoot,
        state: &Dir,
        retained: &Dir,
        journal: &mut Journal,
        hook: &mut dyn FnMut(PublicationPoint) -> Result<()>,
    ) -> Result<PublicationReceipt> {
        preflight_recovery(root, retained, journal, true)?;
        discard_recovery_siblings(root, journal)?;
        for index in 0..journal.changes.len() {
            root.check_binding()?;
            let change = &journal.changes[index];
            let path = PortableRelPath::parse(&change.target, PathSyntax::ProjectContent)?;
            let current = current_file(root, &path, change)?;
            let fingerprint = current
                .as_ref()
                .map(|value| Fingerprint::from(&content(value)));
            if !fingerprints_match(fingerprint.as_ref(), change.after.as_ref()) {
                ensure!(
                    fingerprints_match(fingerprint.as_ref(), change.before.as_ref())
                        && journal_identity::matches_optional(
                            change.before_object.as_ref(),
                            current.as_ref().map(|file| file.object),
                        ),
                    publication_conflict(
                        &change.target,
                        change.before.as_ref(),
                        fingerprint.as_ref()
                    )
                );
                let (parent, leaf) = publication_parent(&root.directory, &path)?;
                match &change.after {
                    Some(after) => {
                        let mut source =
                            native::open_file(retained, &candidate_name(journal, index))?;
                        let temporary = change
                            .sibling
                            .as_ref()
                            .context("Replacement has no journal-owned sibling")?;
                        discard_sibling(&parent, temporary)?;
                        let mut candidate = new_retained_file(&parent, temporary)?;
                        let result: Result<()> = (|| {
                            copy_verified_image(
                                &mut source,
                                &mut candidate,
                                after,
                                "Retained candidate is corrupt",
                                &Cancellation::default(),
                            )?;
                            set_permissions(&candidate, after, change.unix_mode)?;
                            hook(PublicationPoint::SiblingWritten)?;
                            candidate.sync_all()?;
                            hook(PublicationPoint::SiblingSynced)?;
                            drop(candidate);
                            // Recheck immediately before replacement, independently of progress flags.
                            check_pending(root, &path, change)?;
                            parent.rename(temporary, &parent, &leaf)?;
                            Ok(())
                        })();
                        if result.is_err() {
                            let _ = parent.remove_file(temporary);
                        }
                        result?;
                    }
                    None => {
                        check_pending(root, &path, change)?;
                        parent.remove_file(&leaf)?;
                    }
                }
                hook(PublicationPoint::TargetChanged)?;
                sync_directory(&parent)?;
                hook(PublicationPoint::DirectorySynced)?;
            }
            journal.changes[index].applied = true;
            write_journal(state, journal)?;
            hook(PublicationPoint::ProgressDurable)?;
        }
        verify_after(root, journal)?;
        hook(PublicationPoint::Verified)?;
        journal.committed = true;
        write_journal(state, journal)?;
        hook(PublicationPoint::Committed)?;
        let mut receipt = receipt(journal);
        receipt.payload_retirement = Some(retention::settle_payloads(state, journal, hook));
        Ok(receipt)
    }

    fn project_state(&self, root: &ProjectReadRoot) -> Result<Dir> {
        root.check_binding()?;
        if let Some(directory) = self.find_project_state(root)? {
            self.associate_project_state(&directory, root)?;
            return Ok(directory);
        }
        let key = root_key(root)?;
        match self.host.create_dir(&key) {
            Ok(()) => sync_directory(&self.host)?,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        let directory = self.host.open_dir_nofollow(&key)?;
        private_directory(&directory)?;
        self.associate_project_state(&directory, root)?;
        Ok(directory)
    }
}

fn candidate_name(journal: &Journal, index: usize) -> String {
    format!(
        "{}-{index}",
        if journal.restoring {
            "restore"
        } else {
            "after"
        }
    )
}

pub(super) fn root_key(root: &ProjectReadRoot) -> Result<String> {
    binding_key(&root.binding.into())
}
fn binding_key(binding: &Binding) -> Result<String> {
    let (seconds, nanos) = binding.created.context(
        "Filesystem lacks durable directory creation identity; publication is unsupported",
    )?;
    Ok(format!(
        "project-{:016x}-{:032x}-{seconds:x}-{nanos:x}",
        binding.volume,
        u128::from_le_bytes(binding.object)
    ))
}

fn discard_sibling(parent: &Dir, name: &str) -> Result<()> {
    match parent.symlink_metadata(name) {
        Ok(metadata) => {
            ensure!(
                metadata.is_file() && !metadata.file_type().is_symlink(),
                "Journal sibling is not a regular file"
            );
            parent.remove_file(name)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

fn discard_recovery_siblings(root: &ProjectReadRoot, journal: &Journal) -> Result<()> {
    // Rebuild journal-owned scratch only after every retained candidate verifies.
    for change in &journal.changes {
        if let Some(sibling) = &change.sibling {
            let path = PortableRelPath::parse(&change.target, PathSyntax::ProjectContent)?;
            match native::parent(&root.directory, &path) {
                Ok((parent, _)) => {
                    discard_sibling(&parent, sibling)?;
                    sync_directory(&parent)?;
                }
                Err(error)
                    if error
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(())
}

fn copy_verified_image(
    source: &mut dyn std::io::Read,
    output: &mut dyn Write,
    expected: &Fingerprint,
    corrupt: &'static str,
    cancel: &Cancellation,
) -> Result<()> {
    let (digest, bytes) = copy_bounded(source, output, expected.bytes, cancel)?;
    ensure!(
        digest == expected.sha256 && bytes == expected.bytes,
        "{corrupt}"
    );
    Ok(())
}

fn preflight_recovery(
    root: &ProjectReadRoot,
    retained: &Dir,
    journal: &Journal,
    verify_candidates: bool,
) -> Result<()> {
    for (index, change) in journal.changes.iter().enumerate() {
        let path = PortableRelPath::parse(&change.target, PathSyntax::ProjectContent)?;
        let actual = current_file(root, &path, change)?;
        let fingerprint = actual
            .as_ref()
            .map(|file| Fingerprint::from(&content(file)));
        if fingerprints_match(fingerprint.as_ref(), change.after.as_ref()) {
            continue;
        }
        check_pending(root, &path, change)?;
        if verify_candidates && let Some(after) = &change.after {
            let mut candidate = native::open_file(retained, &candidate_name(journal, index))?;
            copy_verified_image(
                &mut candidate,
                &mut std::io::sink(),
                after,
                "Retained candidate is corrupt",
                &Cancellation::default(),
            )?;
        }
    }
    let omitted = journal
        .changes
        .iter()
        .filter_map(|change| {
            change
                .sibling
                .as_ref()
                .map(|sibling| match change.target.rsplit_once('/') {
                    Some((parent, _)) => format!("{parent}/{sibling}"),
                    None => sibling.clone(),
                })
        })
        .collect();
    let snapshot = capture_journal_omitting(root, journal, &omitted)?;
    let changing: BTreeSet<_> = journal
        .changes
        .iter()
        .map(|change| change.target.as_str())
        .collect();
    let mut unchanged = BTreeMap::new();
    for (path, observation) in snapshot.entries() {
        if let Observation::File(file) = observation {
            if changing.contains(path.as_str()) {
                continue;
            }
            unchanged.insert(path.as_str().to_owned(), Fingerprint::from(&content(file)));
        }
    }
    let expected: BTreeMap<_, _> = journal
        .expected
        .iter()
        .filter(|(path, _)| !changing.contains(path.as_str()))
        .map(|(path, file)| (path.clone(), file.clone()))
        .collect();
    ensure!(
        inventories_match(&unchanged, &expected),
        "Unchanged project inputs conflict with publication recovery"
    );
    Ok(())
}

fn private_directory(directory: &Dir) -> Result<()> {
    #[cfg(windows)]
    super::windows_privacy::verify(directory)?;
    let file = directory.try_clone()?.into_std_file();
    native::reject_reparse(&file)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        native::readable_directory(directory)?
            .set_permissions(std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
fn lock(directory: &Dir) -> Result<File> {
    let file = lock_file(directory, "operation.lock")?;
    file.try_lock().context("Project publication is busy")?;
    instance_runtime::ensure_stopped(directory)?;
    Ok(file)
}
fn lock_file(directory: &Dir, name: &str) -> Result<File> {
    use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(true)
        .create(true)
        .follow(FollowSymlinks::No);
    let file = directory.open_with(name, &options)?.into_std();
    ensure!(
        file.metadata()?.is_file(),
        "Operation lock is not a regular file"
    );
    Ok(file)
}
fn new_retained_file(directory: &Dir, name: &str) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(directory.open_with(name, &options)?.into_std())
}
fn sync_directory(directory: &Dir) -> Result<()> {
    #[cfg(unix)]
    native::readable_directory(directory)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = directory;
    Ok(())
}
fn write_journal(directory: &Dir, journal: &Journal) -> Result<()> {
    write_record(directory, "journal.json", journal)
}
fn write_record(directory: &Dir, name: &str, record: &impl Serialize) -> Result<()> {
    write_record_from(directory, directory, name, record)
}
fn write_record_from(
    staging: &Dir,
    directory: &Dir,
    name: &str,
    record: &impl Serialize,
) -> Result<()> {
    let bytes = serde_json::to_vec(record)?;
    ensure!(
        bytes.len() as u64 <= JOURNAL_LIMIT,
        "Publication journal exceeds byte limit"
    );
    let (temporary, mut file) = create_temporary(staging)?;
    let result: Result<()> = (|| {
        #[cfg(test)]
        root_state::initialization_checkpoint(name, "allocated");
        file.write_all(&bytes)?;
        #[cfg(test)]
        root_state::initialization_checkpoint(name, "written");
        file.sync_all()?;
        #[cfg(test)]
        root_state::initialization_checkpoint(name, "synced");
        drop(file);
        staging.rename(&temporary, directory, name)?;
        #[cfg(test)]
        root_state::initialization_checkpoint(name, "published");
        sync_directory(directory)?;
        if !std::ptr::eq(staging, directory) {
            sync_directory(staging)?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = staging.remove_file(&temporary);
    }
    result
}
fn load_journal(directory: &Dir) -> Result<Option<Journal>> {
    let mut file = match native::open_file(directory, "journal.json") {
        Ok(file) => file,
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    copy_bounded(
        &mut file,
        &mut bytes,
        JOURNAL_LIMIT,
        &Cancellation::default(),
    )?;
    let journal: Journal = serde_json::from_slice(&bytes).context("Corrupt publication journal")?;
    ensure!(
        matches!(journal.schema, JOURNAL_SCHEMA | LEGACY_JOURNAL_SCHEMA),
        "Unsupported publication journal schema"
    );
    Ok(Some(journal))
}
fn validate_journal(journal: &Journal, root: &ProjectReadRoot) -> Result<()> {
    ensure!(
        journal.root.matches(root.binding),
        "Journal root or schema mismatch"
    );
    ensure!(
        (journal.schema == JOURNAL_SCHEMA && journal.retained_images.is_some())
            || (journal.schema == LEGACY_JOURNAL_SCHEMA && journal.retained_images.is_none()),
        "Unsupported or mixed publication image provenance"
    );
    if let Some(images) = &journal.retained_images {
        ensure!(
            images
                .keys()
                .all(|name| journal.retained_files.contains(name)),
            "Image provenance escapes the declared retained set"
        );
        if !journal.restoring {
            ensure!(
                *images == retention::forward_images(&journal.changes),
                "Forward image provenance does not match the change set"
            );
        }
    }
    PortableRelPath::parse(&journal.operation, PathSyntax::ArtifactName)?;
    ensure!(
        journal.operation.starts_with("op-"),
        "Invalid operation identity"
    );
    let mut collisions = CollisionIndex::default();
    for (index, change) in journal.changes.iter().enumerate() {
        let expected_sibling = change
            .after
            .as_ref()
            .map(|_| format!(".empack-publish-{}-{index}", journal.operation));
        ensure!(
            change.sibling == expected_sibling,
            "Invalid journal-owned sibling"
        );
        let path = PortableRelPath::parse(&change.target, PathSyntax::ProjectContent)?;
        ProjectLayout::classify(&path)?;
        collisions.insert_file(&path)?;
        ensure!(
            change.before.is_some() == change.before_object.is_some(),
            "Invalid prior object binding"
        );
        ensure!(
            !fingerprints_match(change.before.as_ref(), change.after.as_ref()),
            "Journal contains a no-op change"
        );
        ensure!(
            journal.expected.get(&change.target) == change.after.as_ref(),
            "Journal postcondition mismatch"
        );
    }
    let mut expected = CollisionIndex::default();
    for path in journal.expected.keys() {
        let path = PortableRelPath::parse(path, PathSyntax::ProjectContent)?;
        expected.insert_file(&path)?;
    }
    for name in &journal.retained_files {
        PortableRelPath::parse(name, PathSyntax::ArtifactName)?;
        let (kind, index) = name
            .split_once('-')
            .context("Invalid retained object name")?;
        ensure!(
            matches!(kind, "before" | "after" | "restore") && index.parse::<usize>().is_ok(),
            "Invalid retained object name"
        );
    }
    for (index, change) in journal.changes.iter().enumerate() {
        if change.after.is_some() {
            ensure!(
                journal
                    .retained_files
                    .contains(&candidate_name(journal, index)),
                "Journal candidate lacks a retention record"
            );
        }
        if let (Some(images), Some(after)) = (&journal.retained_images, &change.after) {
            ensure!(
                images.get(&candidate_name(journal, index)) == Some(after),
                "Journal candidate image provenance mismatch"
            );
        }
    }
    ensure!(!journal.groups.is_empty(), "Journal lacks capture groups");
    for group in &journal.groups {
        if let Some(filter) = &group.filter {
            filter.matcher()?;
        }
    }
    for path in journal.groups.iter().flat_map(|group| &group.scopes) {
        PortableRelPath::parse(path, PathSyntax::ProjectContent)?;
    }
    Ok(())
}
fn current_file(
    root: &ProjectReadRoot,
    path: &PortableRelPath,
    change: &Change,
) -> Result<Option<FileObservation>> {
    let parent = native::parent(&root.directory, path);
    let (parent, leaf) = match parent {
        Ok(value) => value,
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let mut file = match native::open_file(&parent, &leaf) {
        Ok(file) => file,
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let maximum = change
        .before
        .iter()
        .chain(change.after.iter())
        .map(|value| value.bytes)
        .max()
        .unwrap_or(0);
    Ok(Some(observe_file(
        &mut file,
        maximum,
        &Cancellation::default(),
    )?))
}
fn publication_conflict(
    target: &str,
    expected: Option<&Fingerprint>,
    observed: Option<&Fingerprint>,
) -> anyhow::Error {
    let mut diagnostic = super::diagnostics::Diagnostic::new(
        super::diagnostics::DiagnosticCode::PublicationConflict,
        super::diagnostics::DiagnosticPhase::Publication,
    );
    diagnostic.object = Some(target.into());
    diagnostic.expected = expected.and_then(|value| serde_json::to_string(value).ok());
    diagnostic.observed = observed.and_then(|value| serde_json::to_string(value).ok());
    anyhow::Error::new(diagnostic).context(format!("Publication conflict at {target}"))
}
fn check_pending(root: &ProjectReadRoot, path: &PortableRelPath, change: &Change) -> Result<()> {
    root.check_binding()?;
    let current = current_file(root, path, change)?;
    ensure!(
        fingerprints_match(
            current
                .as_ref()
                .map(|value| Fingerprint::from(&content(value)))
                .as_ref(),
            change.before.as_ref()
        ) && journal_identity::matches_optional(
            change.before_object.as_ref(),
            current.as_ref().map(|value| value.object),
        ),
        publication_conflict(
            &change.target,
            change.before.as_ref(),
            current
                .as_ref()
                .map(|file| Fingerprint::from(&content(file)))
                .as_ref()
        )
    );
    Ok(())
}
fn publication_parent(root: &Dir, path: &PortableRelPath) -> Result<(Dir, String)> {
    let mut directory = root.try_clone()?;
    let mut parts = path.components().peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return Ok((directory, part.to_owned()));
        }
        match directory.open_dir_nofollow(part) {
            Ok(next) => {
                native::reject_reparse(&next.try_clone()?.into_std_file())?;
                directory = next;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                directory.create_dir(part)?;
                sync_directory(&directory)?;
                directory = directory.open_dir_nofollow(part)?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    unreachable!("portable paths are nonempty")
}
fn set_permissions(file: &File, desired: &Fingerprint, previous_mode: Option<u32>) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut mode = previous_mode.unwrap_or(0o644);
        if desired.executable {
            mode |= 0o100;
        } else {
            mode &= !0o100;
        }
        if desired.readonly {
            mode &= !0o222;
        } else {
            mode |= 0o200;
        }
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    {
        let _ = previous_mode;
        let mut permissions = file.metadata()?.permissions();
        permissions.set_readonly(desired.readonly);
        file.set_permissions(permissions)?;
    }
    Ok(())
}
fn capture_journal(
    root: &ProjectReadRoot,
    journal: &Journal,
) -> Result<super::snapshot::NativeSnapshot> {
    capture_journal_omitting(root, journal, &BTreeSet::new())
}
fn capture_journal_omitting(
    root: &ProjectReadRoot,
    journal: &Journal,
    omitted: &BTreeSet<String>,
) -> Result<super::snapshot::NativeSnapshot> {
    let mut captured = None;
    for group in &journal.groups {
        let scopes = group
            .scopes
            .iter()
            .map(|path| PortableRelPath::parse(path, PathSyntax::ProjectContent))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let next = root.capture_filtered_omitting(
            &scopes,
            group.limits,
            group.filter.as_ref(),
            omitted,
            &Cancellation::default(),
        )?;
        captured = Some(match captured {
            None => next,
            Some(previous) => super::snapshot::NativeSnapshot::merge(previous, next)?,
        });
    }
    captured.context("Journal lacks capture groups")
}
fn verify_after(root: &ProjectReadRoot, journal: &Journal) -> Result<()> {
    let snapshot = capture_journal(root, journal)?;
    let actual: BTreeMap<_, _> = snapshot
        .entries()
        .iter()
        .filter_map(|(path, value)| {
            if let Observation::File(file) = value {
                Some((path.as_str().to_owned(), Fingerprint::from(&content(file))))
            } else {
                None
            }
        })
        .collect();
    ensure!(
        inventories_match(&actual, &journal.expected),
        "Published inventory differs from planned postconditions"
    );
    Ok(())
}
fn fingerprints_match(actual: Option<&Fingerprint>, expected: Option<&Fingerprint>) -> bool {
    match (actual, expected) {
        (Some(actual), Some(expected)) => {
            actual.sha256 == expected.sha256
                && actual.bytes == expected.bytes
                && actual.readonly == expected.readonly
                && (!cfg!(unix) || actual.executable == expected.executable)
        }
        (None, None) => true,
        _ => false,
    }
}
fn inventories_match(
    actual: &BTreeMap<String, Fingerprint>,
    expected: &BTreeMap<String, Fingerprint>,
) -> bool {
    actual.len() == expected.len()
        && actual
            .iter()
            .all(|(path, file)| fingerprints_match(Some(file), expected.get(path)))
}

fn receipt(journal: &Journal) -> PublicationReceipt {
    PublicationReceipt {
        disposition: if journal.restoring {
            PublicationDisposition::Restored
        } else {
            PublicationDisposition::Published
        },
        operation: journal.operation.clone(),
        changed_files: journal.changes.len(),
        directory_synced: cfg!(unix),
        executable_bits_verified: cfg!(unix),
        payload_retirement: None,
        storage_accounting_pending: None,
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
pub(in crate::engine) use creation::interrupted_creation_fixture;

/// Shared host-private storage checks; callers choose the directory, never a persisted record.
pub(super) fn open_private_directory(host_state: &Path, create: bool) -> Result<Dir> {
    if create && !host_state.exists() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(host_state)?;
        }
        #[cfg(windows)]
        super::windows_privacy::create_if_absent(host_state)?;
    }
    let metadata = std::fs::symlink_metadata(host_state)?;
    ensure!(
        metadata.is_dir() && !metadata.file_type().is_symlink(),
        "Journal state is not a private directory"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid has no preconditions or borrowed storage.
        ensure!(
            metadata.uid() == unsafe { libc::geteuid() } && metadata.mode() & 0o077 == 0,
            "Journal state must be owned by this user and private (0700)"
        );
    }
    let host = Dir::open_ambient_dir(host_state, cap_std::ambient_authority())?;
    native::reject_reparse(&host.try_clone()?.into_std_file())?;
    #[cfg(windows)]
    super::windows_privacy::verify(&host)?;
    Ok(host)
}
