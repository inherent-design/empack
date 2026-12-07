//! Capacity ownership is distinct from verified source/publication authority.
use super::*;
use crate::engine::retained_cleanup::budget::{Budget, Charge, Purpose, Reservation, WorkerHold};

pub(super) struct StorageOwner {
    publisher: Publisher,
    reservation: Reservation,
}
impl Publisher {
    pub(in crate::engine) fn open_retaining(path: &Path, hold: WorkerHold) -> Result<Self> {
        let mut publisher = Self::open_impl(path, false)?;
        hold.check_root(&publisher.host)?;
        publisher.storage = Some(hold);
        Ok(publisher)
    }
    pub(super) fn admit_storage(
        &self,
        purpose: Purpose,
        charge: Charge,
        namespaces: usize,
        cancel: &Cancellation,
    ) -> Result<Option<StorageOwner>> {
        self.admit_storage_measuring(purpose, namespaces, cancel, || Ok(charge))
    }
    pub(super) fn admit_storage_measuring(
        &self,
        purpose: Purpose,
        namespaces: usize,
        cancel: &Cancellation,
        charge: impl FnOnce() -> Result<Charge>,
    ) -> Result<Option<StorageOwner>> {
        if let Some(hold) = &self.storage {
            hold.check_root(&self.host)?;
            hold.check_purpose(purpose)?;
            return Ok(None);
        }
        let budget = Budget::acquire_bound(
            &self.location,
            native::directory_identity(&self.host)?,
            Default::default(),
        )?;
        budget.reconcile_retired(cancel)?;
        let reservation = budget.reserve(
            purpose,
            format!(
                "{}-{:x}",
                std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
            ),
            charge()?,
            namespaces,
            cancel,
        )?;
        let hold = reservation.hold();
        hold.check_root(&self.host)?;
        Ok(Some(StorageOwner {
            publisher: Self {
                host: self.host.try_clone()?,
                location: self.location.clone(),
                storage: Some(hold),
            },
            reservation,
        }))
    }
    pub(super) fn recovery_storage_charge(&self, root: &ProjectReadRoot) -> Result<Charge> {
        let state = self
            .find_project_state(root)?
            .context("No publication state exists")?;
        let journal = load_journal(&state)?.context("No publication journal exists")?;
        validate_journal(&journal, root)?;
        journal
            .changes
            .iter()
            .try_fold(metadata_charge(), |sum, change| {
                sum.add(Charge {
                    bytes: change.before.as_ref().map_or(0, |before| before.bytes),
                    objects: 1,
                })
            })
    }
}
impl StorageOwner {
    pub fn metadata<T>(self, action: impl FnOnce(&Publisher) -> Result<T>) -> Result<T> {
        let outcome = action(&self.publisher);
        drop(self.publisher);
        let settled = self.reservation.finish();
        match outcome {
            Ok(value) => {
                settled.context("Private-state metadata was written; storage accounting requires inspection before another write")?;
                Ok(value)
            }
            Err(error) => Err(accounting_error(error, settled)),
        }
    }
    pub fn publication(
        self,
        action: impl FnOnce(&Publisher) -> Result<PublicationReceipt>,
    ) -> Result<PublicationReceipt> {
        let outcome = action(&self.publisher);
        drop(self.publisher);
        let settled = self.reservation.finish();
        let mut value = match outcome {
            Ok(value) => value,
            Err(error) => return Err(accounting_error(error, settled)),
        };
        if let Err(error) = settled {
            value.storage_accounting_pending = Some(format!(
                "Publication completed. Storage accounting requires inspection before another write: {error:#}. Check the operation state; do not replay publication"
            ));
        }
        Ok(value)
    }
}

fn accounting_error(original: anyhow::Error, settled: Result<()>) -> anyhow::Error {
    match settled {
        // A known terminal worker may release unused future capacity even when
        // its source operation failed. Actual files stay present and charged;
        // the original error retains partial/recovery semantics and retry rules.
        Ok(()) => original,
        Err(error) => original.context(format!(
            "Storage accounting also requires inspection before another write: {error:#}. This does not change the original operation outcome"
        )),
    }
}

pub(super) fn metadata_charge() -> Charge {
    // Journal/preparation/root association replacement temporarily coexists with
    // its old record. Each record is bounded by JOURNAL_LIMIT at the native writer.
    Charge {
        bytes: 4 * JOURNAL_LIMIT,
        objects: 32,
    }
}
pub(super) fn publication_charge(plan: &empack_core::files::FilePlan) -> Result<Charge> {
    let mut charge = metadata_charge();
    for change in plan.changes() {
        let (before, after) = match change {
            FileChange::Replace { before, after, .. } => (
                match before {
                    empack_core::files::ObservedPath::File(file) => file.bytes,
                    _ => 0,
                },
                after.bytes,
            ),
            FileChange::Remove { before, .. } => (before.bytes, 0),
        };
        charge = charge.add(Charge {
            bytes: before
                .checked_add(after)
                .context("Publication retention size overflow")?,
            objects: 3,
        })?;
    }
    Ok(charge)
}
