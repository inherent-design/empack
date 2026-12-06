//! Resolved additions use captured plans, explicit replacement and retained engine outcomes.
mod batch;
use super::*;
use crate::engine::{
    addition::{self as native_addition, PreparedAddition},
    mrpack::LockedFileKey,
    publication::Publisher,
    runtime::WorkScope,
};
pub(super) use batch::prepare_batch;
pub use batch::{
    BatchPolicy, BlockedBatchGroup, DependencyBatchChange, DependencyBatchIncomplete,
    DependencyBatchItem, DependencyBatchReport, DependencyBatchRequest,
};
use empack_core::{
    addition::AdditionGroup,
    files::{FileChange, FilePlan, ObservedPath},
    model::{Coverage, DependencyKey, LockedDependency, ResolutionLock, ResolvedProject},
};
use std::collections::{BTreeMap, BTreeSet};

pub use empack_core::addition::ReplacementSelection;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ExistingDependencyPolicy {
    #[default]
    RejectExisting,
    UpdateSameIdentity,
    ReplaceSelected(ReplacementSelection),
}
/// Resolved request and explicit per-slot materialization. Provider/local/URL hosts resolve before
/// this boundary; neither the group nor its references grant project publication authority.
pub struct AddRequest {
    /// Bind host resolution to the native document generation from which it was derived.
    pub source_revision: Option<crate::engine::project::ProjectRevision>,
    pub group: AdditionGroup,
    pub content: DependencyContents,
    pub existing: ExistingDependencyPolicy,
}
#[derive(Clone)]
pub struct AddPreview {
    pub batch: Option<DependencyBatchReport>,
    pub plan: PlanId,
    pub bindings: BTreeMap<DependencyKey, DependencyKey>,
    pub existing_roots: BTreeSet<DependencyKey>,
    /// Absent direct declarations restored with an unchanged lock and document-only effects.
    pub restored_roots: BTreeSet<DependencyKey>,
    pub changed_selections: BTreeSet<DependencyKey>,
    /// Explicit update pins changed, replacing automatic preferences; separate from installed selections.
    pub author_pin_changes: BTreeMap<DependencyKey, empack_core::identity::PinSelector>,
    pub existing: ExistingDependencyPolicy,
    pub replaced: BTreeMap<DependencyKey, LockedDependency>,
    pub incomplete_evidence: Vec<DependencyKey>,
    pub files: FilePlan,
    pub replacement: ReplacementSummary,
    /// Canonical slots explicitly recorded as references, not claimed as newly acquired bytes.
    pub references: BTreeSet<LockedFileKey>,
}
pub struct AddReceipt {
    pub batch: Option<DependencyBatchReport>,
    pub plan: PlanId,
    pub publication: PublicationReceipt,
    pub replaced: BTreeMap<DependencyKey, LockedDependency>,
    pub incomplete_evidence: Vec<DependencyKey>,
    pub project: ResolvedProject,
    pub bindings: BTreeMap<DependencyKey, DependencyKey>,
    /// Declaration-only restorations; no retained selection or installed file was changed.
    pub restored_roots: BTreeSet<DependencyKey>,
    /// Canonical slots explicitly recorded as references, not claimed as newly acquired bytes.
    pub references: BTreeSet<LockedFileKey>,
}
/// Exact replacement selections for explicitly requested installed identities. Resolution hosts
/// supply the group; the engine preserves authoring except explicitly requested pin changes.
pub struct UpdateRequest {
    /// Explicit new author pins, validated against the requested resolved selections.
    pub pins: BTreeMap<DependencyKey, empack_core::identity::PinSelector>,
    pub source_revision: Option<crate::engine::project::ProjectRevision>,
    pub group: AdditionGroup,
    pub content: DependencyContents,
}
#[derive(Clone)]
pub struct UpdatePreview {
    pub batch: Option<DependencyBatchReport>,
    pub plan: PlanId,
    pub bindings: BTreeMap<DependencyKey, DependencyKey>,
    pub selected: BTreeSet<DependencyKey>,
    /// Selected roots whose exact pin or manual content assertions changed.
    pub changed_selections: BTreeSet<DependencyKey>,
    /// Explicit update pins changed, replacing automatic preferences; separate from installed selections.
    pub author_pin_changes: BTreeMap<DependencyKey, empack_core::identity::PinSelector>,
    pub files: FilePlan,
    pub replacement: ReplacementSummary,
    /// Canonical slots explicitly recorded as references, not claimed as newly acquired bytes.
    pub references: BTreeSet<LockedFileKey>,
}
impl From<&AddPreview> for UpdatePreview {
    fn from(value: &AddPreview) -> Self {
        Self {
            plan: value.plan,
            bindings: value.bindings.clone(),
            selected: value.existing_roots.clone(),
            changed_selections: value.changed_selections.clone(),
            author_pin_changes: value.author_pin_changes.clone(),
            files: value.files.clone(),
            batch: value.batch.clone(),
            references: value.references.clone(),
            replacement: value.replacement,
        }
    }
}
pub struct UpdateReceipt {
    pub batch: Option<DependencyBatchReport>,
    pub plan: PlanId,
    pub selected: BTreeSet<DependencyKey>,
    /// Selected roots whose exact pin or manual content assertions changed.
    pub changed_selections: BTreeSet<DependencyKey>,
    /// Explicit update pins changed, replacing automatic preferences; separate from installed selections.
    pub author_pin_changes: BTreeMap<DependencyKey, empack_core::identity::PinSelector>,
    pub publication: PublicationReceipt,
    pub project: ResolvedProject,
    pub bindings: BTreeMap<DependencyKey, DependencyKey>,
    /// Canonical slots explicitly recorded as references, not claimed as newly acquired bytes.
    pub references: BTreeSet<LockedFileKey>,
}
/// Selected observed content and its proposed durable description. Every selected payload must
/// already exist and satisfy the supplied evidence. Adoption does not install missing bytes.
pub struct AdoptObservedRequest {
    pub group: AdditionGroup,
}
#[derive(Clone)]
pub struct AdoptObservedPreview {
    pub plan: PlanId,
    pub bindings: BTreeMap<DependencyKey, DependencyKey>,
    pub files: FilePlan,
    pub replacement: ReplacementSummary,
    /// Captured prior resolution and verified proposed resolution for each changed selection.
    pub selections: Vec<AdoptionSelection>,
}
#[derive(Clone, PartialEq, Eq)]
pub struct AdoptionResolution {
    pub dependency: LockedDependency,
    pub required: BTreeSet<DependencyKey>,
    pub coverage: Coverage,
}
#[derive(Clone, PartialEq, Eq)]
pub struct AdoptionSelection {
    pub key: DependencyKey,
    pub before: Option<AdoptionResolution>,
    pub after: AdoptionResolution,
}
pub struct AdoptObservedReceipt {
    pub plan: PlanId,
    pub publication: PublicationReceipt,
    pub project: ResolvedProject,
    pub bindings: BTreeMap<DependencyKey, DependencyKey>,
}
#[derive(Clone)]
enum DependencyChange {
    Add,
    Update(BTreeMap<DependencyKey, empack_core::identity::PinSelector>),
    Adopt,
}
pub(super) struct PreparedAdditionOperation {
    pub(super) view: AddPreview,
    addition: PreparedAddition,
    adoption: Vec<AdoptionSelection>,
}
impl PreparedAdditionOperation {
    pub(super) fn adoption_preview(&self) -> AdoptObservedPreview {
        AdoptObservedPreview {
            plan: self.view.plan,
            bindings: self.view.bindings.clone(),
            files: self.view.files.clone(),
            replacement: self.view.replacement,
            selections: self.adoption.clone(),
        }
    }
}
pub(super) async fn prepare(
    project: ProjectTarget,
    request: AddRequest,
    config: &EngineConfig,
    scope: &mut WorkScope,
) -> Result<RetainedOutput<PreparedAdditionOperation>> {
    prepare_change(project, request, DependencyChange::Add, config, scope).await
}
pub(super) async fn prepare_update(
    project: ProjectTarget,
    request: UpdateRequest,
    config: &EngineConfig,
    scope: &mut WorkScope,
) -> Result<RetainedOutput<PreparedAdditionOperation>> {
    prepare_change(
        project,
        AddRequest {
            source_revision: request.source_revision,
            group: request.group,
            content: request.content,
            existing: ExistingDependencyPolicy::UpdateSameIdentity,
        },
        DependencyChange::Update(request.pins),
        config,
        scope,
    )
    .await
}
pub(super) async fn prepare_adoption(
    project: ProjectTarget,
    request: AdoptObservedRequest,
    config: &EngineConfig,
    scope: &mut WorkScope,
) -> Result<RetainedOutput<PreparedAdditionOperation>> {
    prepare_change(
        project,
        AddRequest {
            source_revision: None,
            group: request.group,
            content: BTreeMap::new(),
            existing: ExistingDependencyPolicy::UpdateSameIdentity,
        },
        DependencyChange::Adopt,
        config,
        scope,
    )
    .await
}
async fn prepare_change(
    project: ProjectTarget,
    request: AddRequest,
    kind: DependencyChange,
    config: &EngineConfig,
    scope: &mut WorkScope,
) -> Result<RetainedOutput<PreparedAdditionOperation>> {
    let ProjectTarget::Existing(project) = project else {
        anyhow::bail!("Addition requires an existing project")
    };
    ensure!(project.is_absolute(), "Project selection must be absolute");
    let state = config.state_root.clone();
    let limits = config.snapshot;
    let policy = request.existing.clone();
    let adopt = matches!(&kind, DependencyChange::Adopt);
    let requested_pins = match &kind {
        DependencyChange::Update(pins) => pins.clone(),
        _ => BTreeMap::new(),
    };
    let work = scope.spawn_blocking(config.resources.capture, config.resources.prepared, move |cancel| {
        let reader = ProjectReader::new(RecoveryReader::new(state));
        let snapshot = match kind {
            DependencyChange::Adopt => reader.capture_adoption(&project, &request.group, limits, &cancel)?,
            DependencyChange::Add if matches!(&request.existing, ExistingDependencyPolicy::ReplaceSelected(_)) => {
                let ExistingDependencyPolicy::ReplaceSelected(selection) = &request.existing else { unreachable!() };
                reader.capture_dependency_replacement(&project, &request.group, selection, limits, &cancel)?
            }
            _ => reader.capture_addition(&project, &request.group, limits, &cancel)?,
        };
        snapshot.require_revision(request.source_revision)?;
        let author_pin_changes = requested_pins.into_iter().filter(|(key, pin)| snapshot.workspace().intent().intent().roots.get(key).is_some_and(|root| root.selection != empack_core::model::DependencySelection::ProviderPin(pin.clone()))).collect::<BTreeMap<_, _>>();
        let planned = match kind {
            DependencyChange::Add => match &request.existing {
                ExistingDependencyPolicy::ReplaceSelected(selection) => native_addition::plan_replacement(snapshot, &request.group, request.content, selection, &cancel)?,
                _ => native_addition::plan_addition(snapshot, &request.group, request.content, &cancel)?,
            },
            DependencyChange::Update(pins) => native_addition::plan_update(snapshot, &request.group, request.content, &pins, &cancel)?,
            DependencyChange::Adopt => native_addition::plan_adoption(snapshot, &request.group, &cancel)?,
        };
        ensure!(request.existing != ExistingDependencyPolicy::RejectExisting
            || planned.candidate().plan().existing_roots().is_empty()
            || (planned.candidate().plan().existing_roots().is_subset(planned.candidate().plan().restored_roots()) && planned.changes_only_documents()),
            "Requested dependency already exists; updating the same identity requires explicit authorization. Only an absent author root with an unchanged retained lock and document-only changes can be restored by add");
        Ok::<_, anyhow::Error>((planned, author_pin_changes))
    })?;
    let planned = scope.accept(work.wait().await?)?.transpose()?;
    let (resources, retained) = project_change::resources(planned.0.bytes()?, config)?;
    let work = scope.spawn_blocking(resources, retained, move |cancel| {
        let ((planned, author_pin_changes), _reservation) = planned.into_parts();
        let adoption = if adopt {
            let next = planned.candidate().project().lock();
            planned
                .candidate()
                .plan()
                .bindings()
                .values()
                .filter_map(|key| {
                    let summarize = |lock: &ResolutionLock| {
                        lock.dependencies
                            .get(key)
                            .map(|dependency| AdoptionResolution {
                                dependency: dependency.clone(),
                                required: lock.required_edges.get(key).cloned().unwrap_or_default(),
                                coverage: lock
                                    .coverage
                                    .get(key)
                                    .cloned()
                                    .unwrap_or(Coverage::Unknown),
                            })
                    };
                    let before = planned.prior_lock().and_then(summarize);
                    let after = summarize(next).expect("planned binding has a verified dependency");
                    (before.as_ref() != Some(&after)).then(|| AdoptionSelection {
                        key: key.clone(),
                        before,
                        after,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let changed_selections = planned
            .candidate()
            .plan()
            .existing_roots()
            .iter()
            .filter(|key| {
                let before = planned
                    .prior_lock()
                    .and_then(|lock| lock.dependencies.get(*key));
                let after = planned.candidate().project().lock().dependencies.get(*key);
                match (before, after) {
                    (Some(before), Some(after))
                        if before.selected.is_some() || after.selected.is_some() =>
                    {
                        before.selected != after.selected
                    }
                    (Some(before), Some(after)) => {
                        before
                            .files
                            .as_slice()
                            .iter()
                            .map(|file| (&file.slot, &file.expected))
                            .collect::<Vec<_>>()
                            != after
                                .files
                                .as_slice()
                                .iter()
                                .map(|file| (&file.slot, &file.expected))
                                .collect::<Vec<_>>()
                    }
                    _ => true,
                }
            })
            .cloned()
            .collect();
        let restored_roots = if planned.changes_only_documents() {
            planned.candidate().plan().restored_roots().clone()
        } else {
            BTreeSet::new()
        };
        let addition = planned.stage(&cancel)?;
        let files = addition.files().clone();
        let view = AddPreview {
            batch: None,
            plan: PlanId(
                NEXT_PLAN
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                    .map_err(|_| anyhow::anyhow!("Plan identifier exhausted"))?,
            ),
            bindings: addition.candidate().plan().bindings().clone(),
            existing_roots: addition.candidate().plan().existing_roots().clone(),
            restored_roots,
            changed_selections,
            author_pin_changes,
            replaced: addition.candidate().plan().replaced().clone(),
            incomplete_evidence: addition.candidate().plan().incomplete_evidence().to_vec(),
            existing: policy,
            references: addition.references().clone(),
            replacement: project_change::summary(&files)?,
            files,
        };
        Ok::<_, anyhow::Error>(PreparedAdditionOperation {
            view,
            addition,
            adoption,
        })
    })?;
    scope.accept(work.wait().await?)?.transpose()
}
impl super::mutation_cache::StagedMutation for PreparedAdditionOperation {
    fn cache_parts(&mut self) -> (&ResolvedProject, &mut crate::engine::staging::FrozenStage) {
        self.addition.cache_parts()
    }
}
pub(super) async fn run(
    prepared: RetainedOutput<PreparedAdditionOperation>,
    config: EngineConfig,
    cache: Option<crate::engine::content::cache::ContentCache>,
    mut scope: WorkScope,
) -> Result<ExecutionOutcome, RuntimeError> {
    let cancel = scope.cancellation();
    let result = async {
        let prepared = super::mutation_cache::publish(prepared, cache, &mut scope).await?;
        execute(prepared, config, &mut scope).await
    }
    .await;
    Ok(match result {
        Ok(receipt) => {
            let partial = receipt
                .batch
                .as_ref()
                .filter(|report| !report.blocked.is_empty())
                .cloned();
            let receipt = ExecutionReceipt::Add(Box::new(receipt));
            match partial {
                Some(report) => ExecutionOutcome::PartiallyCompleted {
                    receipt,
                    cause: DependencyBatchIncomplete(report).into(),
                },
                None => ExecutionOutcome::Completed(receipt),
            }
        }
        Err(error) => ExecutionOutcome::failed(error, cancel.is_cancelled()),
    })
}
pub(super) async fn run_update(
    prepared: RetainedOutput<PreparedAdditionOperation>,
    config: EngineConfig,
    cache: Option<crate::engine::content::cache::ContentCache>,
    scope: WorkScope,
) -> Result<ExecutionOutcome, RuntimeError> {
    let selected = prepared.view.existing_roots.clone();
    let changed_selections = prepared.view.changed_selections.clone();
    let author_pin_changes = prepared.view.author_pin_changes.clone();
    let convert = |receipt: Box<RetainedOutput<AddReceipt>>| {
        ExecutionReceipt::Update(Box::new(receipt.map(|value| UpdateReceipt {
            batch: value.batch,
            plan: value.plan,
            selected,
            changed_selections,
            author_pin_changes,
            publication: value.publication,
            project: value.project,
            bindings: value.bindings,
            references: value.references,
        })))
    };
    Ok(match run(prepared, config, cache, scope).await? {
        ExecutionOutcome::Completed(ExecutionReceipt::Add(receipt)) => {
            ExecutionOutcome::Completed(convert(receipt))
        }
        ExecutionOutcome::PartiallyCompleted {
            receipt: ExecutionReceipt::Add(receipt),
            cause,
        } => ExecutionOutcome::PartiallyCompleted {
            receipt: convert(receipt),
            cause,
        },
        other => other,
    })
}

pub(super) async fn run_adoption(
    prepared: RetainedOutput<PreparedAdditionOperation>,
    config: EngineConfig,
    scope: WorkScope,
) -> Result<ExecutionOutcome, RuntimeError> {
    Ok(match run(prepared, config, None, scope).await? {
        ExecutionOutcome::Completed(ExecutionReceipt::Add(receipt)) => ExecutionOutcome::Completed(
            ExecutionReceipt::AdoptObserved(Box::new(receipt.map(|value| AdoptObservedReceipt {
                plan: value.plan,
                publication: value.publication,
                project: value.project,
                bindings: value.bindings,
            }))),
        ),
        other => other,
    })
}
async fn execute(
    prepared: RetainedOutput<PreparedAdditionOperation>,
    config: EngineConfig,
    scope: &mut WorkScope,
) -> Result<RetainedOutput<AddReceipt>> {
    let bytes = prepared
        .view
        .files
        .changes()
        .iter()
        .try_fold(0u64, |sum, change| {
            let bytes = match change {
                FileChange::Replace { before, after, .. } => {
                    after.bytes.checked_add(match before {
                        ObservedPath::File(file) => file.bytes,
                        _ => 0,
                    })
                }
                FileChange::Remove { before, .. } => Some(before.bytes),
            }
            .context("Addition publication size overflow")?;
            sum.checked_add(bytes)
                .context("Addition publication size overflow")
        })?;
    let mut resources = config.resources.assembly;
    resources.scratch_bytes = resources.scratch_bytes.max(bytes);
    let progress = scope.progress_reporter();
    let work = scope.spawn_blocking(resources, config.resources.receipt, move |cancel| {
        cancel.check()?;
        let (prepared, _reservation) = prepared.into_parts();
        progress(WorkProgress::PublishingChanges);
        let receipt = prepared
            .addition
            .publish(&Publisher::open(&config.state_root)?, &cancel)?;
        Ok::<_, anyhow::Error>(AddReceipt {
            batch: prepared.view.batch,
            plan: prepared.view.plan,
            publication: receipt.publication,
            project: receipt.project,
            bindings: prepared.view.bindings,
            restored_roots: prepared.view.restored_roots,
            references: prepared.view.references,
            replaced: prepared.view.replaced,
            incomplete_evidence: prepared.view.incomplete_evidence,
        })
    })?;
    scope
        .accept_publication(work.wait().await.map_err(PublicationWorkerFailed)?)?
        .transpose()
}
