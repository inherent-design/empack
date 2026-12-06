//! Explicit retry of a selected root's settled staging; never an inferred store-wide purge.
use super::*;
use sha2::{Digest, Sha256};

/// Read-only preparation binds exact journal, directory and image observations.
/// Private fields cannot be deserialized into retirement authority.
pub struct PreparedPayloadRetirement {
    root: ObjectIdentity,
    state: ObjectIdentity,
    journal: [u8; 32],
    operation: String,
    images: retention::ImageReadSet,
    bytes: u64,
}
/// Successful unlinks observed during this cleanup invocation, independent of
/// the publication's original changed-file count and of exclusive physical yield.
pub struct RetiredPublicationPayloads {
    pub publication: PublicationReceipt,
    pub removed_files: u64,
    pub removed_bytes: u64,
}
impl PreparedPayloadRetirement {
    pub(crate) fn basis(&self) -> [u8; 32] {
        self.journal
    }
    pub fn operation(&self) -> &str {
        &self.operation
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn files(&self) -> impl Iterator<Item = (&str, u64)> {
        self.images.files()
    }
}
fn revision(journal: &Journal) -> Result<[u8; 32]> {
    Ok(Sha256::digest(serde_json::to_vec(journal)?).into())
}
impl Publisher {
    /// Existing state only. The selected project need not contain valid author documents.
    pub fn prepare_payload_retirement(
        &self,
        root: &ProjectReadRoot,
        cancel: &Cancellation,
    ) -> Result<Option<PreparedPayloadRetirement>> {
        cancel.check()?;
        root.check_binding()?;
        let Some(state) = self.find_project_state(root)? else {
            return Ok(None);
        };
        let lock = native::open_file(&state, "operation.lock")?;
        lock.try_lock_shared()
            .context("Publication is busy; retry inspection after its owner retires")?;
        let Some(journal) = load_journal(&state)? else {
            return Ok(None);
        };
        validate_journal(&journal, root)?;
        ensure!(
            journal.committed,
            "Active recovery data is required; inspect recovery before cleanup"
        );
        let (_, images) = retention::observe_images(&state, &journal, cancel)?;
        let bytes = images.files().try_fold(0u64, |sum, (_, bytes)| {
            sum.checked_add(bytes).context("Retirement size overflow")
        })?;
        root.check_binding()?;
        Ok(Some(PreparedPayloadRetirement {
            root: root.binding,
            state: native::directory_identity(&state)?,
            journal: revision(&journal)?,
            operation: journal.operation.clone(),
            images,
            bytes,
        }))
    }
    /// Approval consumes an opaque native plan, then checks its full basis under ownership.
    /// Partial unlink observation remains separate from the original publication result.
    pub fn retire_prepared_payloads(
        &self,
        root: &ProjectReadRoot,
        prepared: PreparedPayloadRetirement,
        cancel: &Cancellation,
    ) -> Result<RetiredPublicationPayloads> {
        cancel.check()?;
        root.check_binding()?;
        ensure!(
            root.binding == prepared.root,
            "Cleanup selected a different root"
        );
        let state = self
            .find_project_state(root)?
            .context("Cleanup state disappeared; inspect again")?;
        ensure!(
            native::directory_identity(&state)? == prepared.state,
            "Cleanup state identity changed"
        );
        let lock = native::open_file(&state, "operation.lock")?;
        lock.try_lock()
            .context("Publication is busy; inspect again before cleanup")?;
        let journal = load_journal(&state)?.context("Cleanup journal disappeared")?;
        validate_journal(&journal, root)?;
        ensure!(
            revision(&journal)? == prepared.journal,
            "Cleanup journal changed; inspect again"
        );
        let (_, current) = retention::observe_images(&state, &journal, cancel)?;
        ensure!(
            current == prepared.images,
            "Cleanup images changed after inspection; inspect again"
        );
        cancel.check()?;
        let mut publication = receipt(&journal);
        let (observation, removed_files, removed_bytes) = retention::settle_selected_payloads(
            &state,
            &journal,
            &mut |_| Ok(()),
            Some(&prepared.images),
        );
        publication.payload_retirement = Some(observation);
        Ok(RetiredPublicationPayloads {
            publication,
            removed_files,
            removed_bytes,
        })
    }
}
