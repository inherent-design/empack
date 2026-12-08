//! Selected provider requests and dependency mutation plans share native publication.
use super::*;
use crate::{
    engine::{
        acquisition::HttpAcquisition,
        addition::{
            DirectFileInput, DirectFileLimits, DirectFileSource, FileAddition,
            ResolvedAdditionBatch,
        },
        api::{
            AddRequest, AdoptObservedRequest, BatchPolicy, DependencyBatchChange,
            DependencyBatchIncomplete, DependencyBatchItem, DependencyBatchRequest,
            ExistingDependencyPolicy, RemoveRequest, Request, SyncRequest, UpdateRequest,
        },
        content::SourceEvidencePolicy,
        project::ProjectReader,
        providers::{
            ClosureLimits, ProviderAddInput, ProviderAdditionOutcome, ProviderCatalog,
            ReleasePolicy,
        },
        publication::RecoveryReader,
    },
    networking::rate_budget::HostBudgetRegistry,
};
use empack_core::model::NonEmpty;
use std::{collections::BTreeMap, sync::Arc};
mod adoption;
mod update_report;
pub(super) use update_report::{UpdateOutput, UpdatePreviewReport};
mod identification;

/// Resolve every selected provider root and its required closure, then record exact references.
/// Search/UI selection and local/direct-file acquisition are separate host inputs. This path
/// never claims to have materialized remote payloads merely because their records were saved.
pub async fn add_providers(
    session: &dyn Session,
    inputs: NonEmpty<ProviderAddInput>,
    releases: impl Into<Option<ReleasePolicy>> + Send,
    existing: ExistingDependencyPolicy,
) -> Result<()> {
    let catalog = ProviderCatalog::new(
        session
            .config()
            .app_config()
            .curseforge_api_client_key
            .clone(),
        Arc::new(HostBudgetRegistry::new()),
    )?;
    add_with_catalog(session, inputs, releases, existing, catalog).await
}
async fn add_with_catalog(
    session: &dyn Session,
    inputs: NonEmpty<ProviderAddInput>,
    releases: impl Into<Option<ReleasePolicy>> + Send,
    existing: ExistingDependencyPolicy,
    catalog: ProviderCatalog,
) -> Result<()> {
    let transport = acquisition_with_cache_lookup(
        session,
        catalog.configure_acquisition(HttpAcquisition::new()?),
    )?;
    let mut limits = DirectFileLimits::default();
    limits.transfer.deadline = Duration::from_secs(session.config().app_config().net_timeout);
    add_with_services(
        session,
        NonEmpty::new(
            inputs
                .into_vec()
                .into_iter()
                .map(AddHostInput::Provider)
                .collect(),
        )?,
        releases,
        SourceEvidencePolicy::Compatibility,
        existing,
        AdditionServices {
            catalog,
            transport,
            files: limits,
        },
    )
    .await
}

/// All requested provider roots and direct files resolve into one publication plan.
pub enum AddHostInput {
    Provider(ProviderAddInput),
    File(DirectFileInput),
    /// Provider identification is explicit; failed discovery cannot become a local fallback.
    IdentifiedFile {
        source: DirectFileSource,
        kind: Option<empack_core::model::ContentKind>,
        file_plan: Option<crate::engine::documents::ProviderFileSelection>,
        providers: NonEmpty<empack_core::model::ProviderKind>,
    },
}
pub(super) struct AdditionServices {
    pub catalog: ProviderCatalog,
    pub transport: HttpAcquisition,
    pub files: DirectFileLimits,
}
pub async fn add(
    session: &dyn Session,
    inputs: NonEmpty<AddHostInput>,
    releases: impl Into<Option<ReleasePolicy>> + Send,
    evidence: SourceEvidencePolicy,
    existing: ExistingDependencyPolicy,
) -> Result<()> {
    let services = configured_services(session)?;
    add_with_services(session, inputs, releases, evidence, existing, services).await
}
pub(super) async fn adopt_with_services(
    session: &dyn Session,
    inputs: NonEmpty<AddHostInput>,
    services: AdditionServices,
) -> Result<()> {
    change_with_services(
        session,
        inputs,
        None,
        SourceEvidencePolicy::Compatibility,
        Change::Adopt,
        services,
        BatchPolicy::AllRequested,
    )
    .await
}
/// Empty resolution context for a first-lock adoption, never a publication candidate.
pub(super) fn adoption_context(
    source: &crate::engine::documents::DecodedIntent,
) -> Result<empack_core::model::ResolvedProject> {
    use empack_core::model::*;
    let mut intent = source.intent().clone();
    ensure!(
        intent.runtime.loader == LoaderKind::Vanilla || intent.runtime.loader_version.is_some(),
        "First-lock adoption requires an exact authored loader version"
    );
    intent.roots.clear();
    let source = crate::engine::documents::DocumentCodec.decode_intent(
        &crate::engine::documents::DocumentCodec.encode_intent(&intent)?,
        "adoption resolution context",
    )?;
    let revision = source.semantic_revision();
    let lock = ResolutionLock {
        acceptable_versions: intent.runtime.acceptable_versions.clone(),
        intent_revision: revision,
        resolver: "empack-adoption-v0.5".into(),
        dependencies: Default::default(),
        required_edges: Default::default(),
        coverage: Default::default(),
        runtime: RuntimeResolution {
            minecraft: intent.runtime.minecraft.clone(),
            loader: intent.runtime.loader,
            loader_version: intent.runtime.loader_version.clone(),
        },
    };
    Ok(ResolvedProject::validate(intent, lock, revision)?)
}

pub(super) fn configured_services(session: &dyn Session) -> Result<AdditionServices> {
    let config = session.config().app_config();
    let catalog = ProviderCatalog::new(
        config.curseforge_api_client_key.clone(),
        Arc::new(HostBudgetRegistry::new()),
    )?;
    let transport = acquisition_with_cache_lookup(
        session,
        catalog.configure_acquisition(HttpAcquisition::new()?),
    )?;
    let mut files = DirectFileLimits::default();
    files.transfer.deadline = Duration::from_secs(config.net_timeout);
    Ok(AdditionServices {
        catalog,
        transport,
        files,
    })
}
pub(super) mod selection;
pub(super) use selection::UpdateSelection;

enum Change {
    Add(ExistingDependencyPolicy),
    Update {
        selection: UpdateSelection,
        pins: BTreeMap<empack_core::model::DependencyKey, empack_core::identity::PinSelector>,
        mode: ApplicationMode,
        output: UpdateOutput,
    },
    Adopt,
}

pub(super) struct UpdateExecution {
    pub selection: UpdateSelection,
    pub batch: BatchPolicy,
    pub pins: BTreeMap<empack_core::model::DependencyKey, empack_core::identity::PinSelector>,
    pub mode: ApplicationMode,
    pub output: UpdateOutput,
}

pub(super) async fn add_with_services(
    session: &dyn Session,
    inputs: NonEmpty<AddHostInput>,
    releases: impl Into<Option<ReleasePolicy>> + Send,
    evidence: SourceEvidencePolicy,
    existing: ExistingDependencyPolicy,
    services: AdditionServices,
) -> Result<()> {
    change_with_services(
        session,
        inputs,
        releases,
        evidence,
        Change::Add(existing),
        services,
        BatchPolicy::AllRequested,
    )
    .await
}
pub(super) async fn add_batch_with_services(
    session: &dyn Session,
    inputs: NonEmpty<AddHostInput>,
    releases: impl Into<Option<ReleasePolicy>> + Send,
    evidence: SourceEvidencePolicy,
    existing: ExistingDependencyPolicy,
    services: AdditionServices,
    policy: BatchPolicy,
) -> Result<()> {
    change_with_services(
        session,
        inputs,
        releases,
        evidence,
        Change::Add(existing),
        services,
        policy,
    )
    .await
}
pub(super) async fn update_batch_with_services(
    session: &dyn Session,
    inputs: NonEmpty<AddHostInput>,
    releases: impl Into<Option<ReleasePolicy>> + Send,
    evidence: SourceEvidencePolicy,
    services: AdditionServices,
    execution: UpdateExecution,
) -> Result<()> {
    change_with_services(
        session,
        inputs,
        releases,
        evidence,
        Change::Update {
            selection: execution.selection,
            pins: execution.pins,
            mode: execution.mode,
            output: execution.output,
        },
        services,
        execution.batch,
    )
    .await
}
async fn change_with_services(
    session: &dyn Session,
    inputs: NonEmpty<AddHostInput>,
    releases: impl Into<Option<ReleasePolicy>> + Send,
    evidence: SourceEvidencePolicy,
    mut change: Change,
    services: AdditionServices,
    batch: BatchPolicy,
) -> Result<()> {
    let selecting = matches!(
        &change,
        Change::Update {
            selection: UpdateSelection::Interactive,
            ..
        }
    );
    if selecting {
        ensure!(
            !session.config().app_config().yes && session.interactive().can_choose(),
            crate::application::cli::CommandInputRequired(
                "Version selection requires an interactive terminal; use --pin KEY=VERSION_ID without --select"
            )
        );
        ensure!(
            matches!(
                &change,
                Change::Update {
                    output: UpdateOutput { json: false, .. },
                    ..
                }
            ),
            crate::application::cli::CommandInputRequired(
                "--select cannot be combined with --json"
            )
        );
        ensure!(
            inputs
                .as_slice()
                .iter()
                .all(|input| matches!(input, AddHostInput::Provider(_)))
                && matches!(&change, Change::Update { pins, .. } if pins.is_empty()),
            crate::application::cli::CommandInputRequired(
                "--select requires provider dependencies and cannot be combined with --pin"
            )
        );
    }
    let releases = releases.into();
    let update = matches!(&change, Change::Update { .. });
    let update_mode = match &change {
        Change::Update { mode, .. } => *mode,
        _ => ApplicationMode::Apply,
    };
    let update_output = match &change {
        Change::Update { output, .. } => *output,
        _ => UpdateOutput::default(),
    };
    let mut requested = Vec::new();
    let mut source_kinds = BTreeMap::new();
    let adopt = matches!(&change, Change::Adopt);
    session.process().check_cancelled()?;
    let (invocation, project) = project_path(session)?;
    let config = session.config().app_config();
    let shared = governor(config);
    let engine = engine_with_governor(config, &invocation, shared.clone())?;
    let state = state_root(config, &invocation)?;
    let mut providers = Vec::new();
    let mut files = Vec::new();
    let mut tracked_sources = std::collections::BTreeSet::new();
    let mut identify = Vec::new();
    for input in inputs.into_vec() {
        match input {
            AddHostInput::Provider(input) => {
                if let Some(key) = &input.key {
                    requested.push(key.as_str().to_owned());
                    source_kinds.insert(key.as_str().to_owned(), "provider");
                }
                providers.push(input);
            }
            AddHostInput::IdentifiedFile {
                mut source,
                kind,
                file_plan,
                providers,
            } => {
                if let DirectFileSource::Local(path) = &mut source {
                    *path = absolute(&invocation, path);
                }
                identify.push(identification::Input {
                    source,
                    kind,
                    file_plan,
                    providers,
                });
            }
            AddHostInput::File(mut input) => {
                requested.push(input.key.as_str().to_owned());
                source_kinds.insert(
                    input.key.as_str().to_owned(),
                    match &input.source {
                        DirectFileSource::Local(_) | DirectFileSource::TrackedLocal { .. } => {
                            "local"
                        }
                        _ => "url",
                    },
                );
                if let DirectFileSource::Local(path)
                | DirectFileSource::ObservedUrl { path, .. }
                | DirectFileSource::TrackedLocal { path, .. } = &mut input.source
                {
                    *path = absolute(&invocation, path);
                }
                match &input.source {
                    DirectFileSource::TrackedLocal { path, source } => {
                        ensure!(
                            path == &project.join(source.as_str()),
                            "Tracked source differs from its project-relative declaration"
                        );
                        tracked_sources.insert(source.clone());
                    }
                    DirectFileSource::ObservedUrl { path, .. } => {
                        tracked_sources.insert(empack_core::path::PortableRelPath::parse(
                            path.strip_prefix(&project)
                                .context("Observed URL source is outside its project")?
                                .to_str()
                                .context("Observed URL source is not UTF-8")?,
                            empack_core::path::PathSyntax::ProjectContent,
                        )?);
                    }
                    _ => {}
                }
                files.push(input);
            }
        }
    }
    let selected = project.clone();
    let mut limits = ClosureLimits::default();
    limits.selection.catalog.deadline = Duration::from_secs(config.net_timeout);
    let (report_sender, mut report_receiver) = tokio::sync::oneshot::channel();
    let (mut selector, questions) = if selecting {
        let (selector, questions) = selection::channel();
        (Some(selector), Some(questions))
    } else {
        (None, None)
    };
    let result = async {
        let resolution = scoped_with_selections(
            session,
            shared,
            update_output.quiet,
            questions,
            move |mut scope| async move {
                let work =
                    scope.spawn_blocking(
                        ResourceRequest {
                            jobs: 1,
                            memory_bytes: 64 << 20,
                            open_files: 16,
                            ..Default::default()
                        },
                        ResourceRequest {
                            memory_bytes: 64 << 20,
                            open_files: 4,
                            ..Default::default()
                        },
                        move |cancel| {
                            let workspace = ProjectReader::new(RecoveryReader::new(state))
                                .capture(&selected, &[], SnapshotLimits::default(), &cancel)?;
                            if !tracked_sources.is_empty() {
                                workspace.root().capture(
                                    &tracked_sources.into_iter().collect::<Vec<_>>(),
                                    SnapshotLimits::default(),
                                    &cancel,
                                )?;
                            }
                            Ok::<_, anyhow::Error>(workspace)
                        },
                    )?;
                let snapshot = scope.accept(work.wait().await?)?.transpose()?;
                let revision = snapshot.revision();
                let current = if adopt && snapshot.prior_lock().is_none() {
                    adoption_context(snapshot.intent())?
                } else {
                    snapshot.require_resolved()?
                };
                let mut supplied = identification::resolve(
                    &mut scope,
                    identify,
                    &mut providers,
                    &services,
                    evidence,
                )
                .await?;
                let provider = if providers.is_empty() {
                    None
                } else {
                    let resolved = if update {
                        let analysis = services
                            .catalog
                            .analyze_provider_update(
                                &mut scope,
                                &current,
                                NonEmpty::new(providers)?,
                                crate::engine::providers::UpdateAnalysisOptions {
                                    releases,
                                    limits,
                                    selector: selector.as_mut().map(|value| value as &mut dyn crate::engine::providers::UpdateVersionSelector),
                                },
                                |_| {},
                            )
                            .await?;
                        let _ = report_sender.send((analysis.report, analysis.selected_pins));
                        analysis.proposal
                    } else {
                        services
                            .catalog
                            .resolve_addition(
                                &mut scope,
                                &current,
                                NonEmpty::new(providers)?,
                                releases,
                                limits,
                            )
                            .await
                    }
                    .map_err(|error| {
                        provider_failure(
                            error,
                            limits.selection.catalog.deadline,
                            batch == BatchPolicy::ContinueIndependent,
                        )
                    })?;
                    match resolved {
                        ProviderAdditionOutcome::Ready(addition) => Some(addition),
                        ProviderAdditionOutcome::Archives(draft) => Some(
                            draft
                                .acquire_with_supplied(
                                    &mut scope,
                                    &services.transport,
                                    evidence,
                                    services.files,
                                    &mut supplied,
                                )
                                .await?,
                        ),
                        ProviderAdditionOutcome::NeedsInput(closure) => {
                            return Err(anyhow::Error::new(
                                crate::engine::providers::UnresolvedDependencies {
                                    issues: closure.issues,
                                },
                            )
                            .context("Requested dependencies were not saved"));
                        }
                    }
                };
                let provider_content = match &provider {
                    Some(provider) if !supplied.is_empty() && !adopt => Some(
                        identification::content(
                            &mut scope, provider, supplied, &services, evidence,
                        )
                        .await?,
                    ),
                    _ => None,
                };
                let files = if files.is_empty() {
                    None
                } else {
                    Some(
                        FileAddition::acquire(
                            &mut scope,
                            &current,
                            NonEmpty::new(files)?,
                            &services.transport,
                            evidence,
                            services.files,
                        )
                        .await?,
                    )
                };
                let addition = ResolvedAdditionBatch::combine_with_content(
                    &mut scope,
                    current,
                    provider,
                    provider_content,
                    files,
                )
                .await?;
                Ok((addition, revision))
            },
        )
        .await;
        // Preserve useful independent discoveries before reporting a blocked proposal.
        // Successful proposals continue to the exact native preview below.
        let (observations, selected_pins) = report_receiver.try_recv().ok()
            .map(|(report, pins)| (Some(report), pins)).unwrap_or_default();
        let repeat_command = selection::repeat_command(&project, &requested, &selected_pins);
        if let Change::Update { pins, .. } = &mut change {
            pins.extend(selected_pins);
        }
        let mut report = UpdatePreviewReport::new(requested, source_kinds, observations);
        report.repeat_command = repeat_command;
        if update && let Err(error) = &resolution {
            report.failed(error);
            report.present(session, update_output)?;
            report.finish(session, update_output);
        }
        let (addition, revision) = resolution?;
        if !update {
            for (key, dependency) in addition.group().dependencies() {
                use empack_core::model::ResolvedIdentity;
                let status = session.display().status();
                status.labelled(if adopt { "RECORD" } else { "ADD" }, &dependency.title, crate::display::providers::StatusTone::Success);
                let source = match &dependency.identity {
                    ResolvedIdentity::Local(_) => "Local file",
                    ResolvedIdentity::Url(_) => "Direct URL",
                    ResolvedIdentity::Provider(empack_core::identity::ProviderProjectId::Modrinth(_)) => "Modrinth",
                    ResolvedIdentity::Provider(empack_core::identity::ProviderProjectId::CurseForge(_)) => "CurseForge",
                };
                status.message(&format!("    Source: {source}"));
                for file in dependency.files.as_slice() {
                    for placement in file.placements.as_slice() {
                        status.message(&format!("    Destination: {} ({})", placement.destination.relative().as_str(), crate::application::labels::layer(placement.layer)));
                        status.message(&format!("    Client: {} | Server: {}", crate::application::labels::requirement(&placement.requirements.client), crate::application::labels::requirement(&placement.requirements.server)));
                    }
                }
                status.message(&format!("    ID: {}", key.as_str()));
                if session.config().app_config().details {
                    status.message(&format!("    Selection: {}", identity_label(&dependency.identity)));
                }
            }
        }
        let request: Request = if batch == BatchPolicy::ContinueIndependent && !adopt {
            let items = addition
                .group()
                .root_groups()
                .into_iter()
                .map(|group| {
                    let content = addition
                        .content()
                        .iter()
                        .filter(|(key, _)| group.dependencies().contains_key(&key.dependency))
                        .map(|(key, value)| (key.clone(), value.clone()))
                        .collect();
                    DependencyBatchItem { group, content }
                })
                .collect();
            DependencyBatchRequest {
                source_revision: Some(revision),
                policy: batch,
                items: NonEmpty::new(items)?,
                change: match change {
                    Change::Add(existing) => DependencyBatchChange::Add(existing),
                    Change::Update { pins, .. } => DependencyBatchChange::Update { pins },
                    Change::Adopt => unreachable!("adoption is not a dependency batch"),
                },
            }
            .into()
        } else {
            match change {
                Change::Add(existing) => AddRequest {
                    source_revision: Some(revision),
                    group: addition.group().clone(),
                    content: addition.content().clone(),
                    existing,
                }
                .into(),
                Change::Update { pins, .. } => UpdateRequest {
                    pins,
                    source_revision: Some(revision),
                    group: addition.group().clone(),
                    content: addition.content().clone(),
                }
                .into(),
                Change::Adopt => AdoptObservedRequest {
                    group: addition.group().clone(),
                }
                .into(),
            }
        };
        let preparation = cancellable(session, engine.prepare(project, request))
            .await
            .and_then(ready);
        if let Err(error) = &preparation {
            if update {
                report.failed(error);
                report.present(session, update_output)?;
                report.finish(session, update_output);
            } else if let Some(batch) = error.downcast_ref::<DependencyBatchIncomplete>() {
                show_batch(session, Some(&batch.0));
            }
        }
        let prepared = preparation?;
        drop(addition);
        if adopt {
            publish_adoption(session, &engine, prepared).await
        } else if update {
            publish_update(
                session,
                &engine,
                prepared,
                update_mode,
                update_output,
                report,
            )
            .await
        } else {
            publish_addition(session, &engine, prepared).await
        }
    }
    .await;
    engine.shutdown().await;
    result
}
mod text;

pub(super) fn provider_failure(
    error: anyhow::Error,
    timeout: Duration,
    independent: bool,
) -> anyhow::Error {
    let deadline = matches!(
        error.downcast_ref::<crate::engine::providers::CatalogError>(),
        Some(crate::engine::providers::CatalogError::Deadline)
    ) || matches!(
        error.downcast_ref::<crate::engine::acquisition::TransferError>(),
        Some(crate::engine::acquisition::TransferError::Deadline)
    );
    let mut context = if deadline {
        format!(
            "Dependency lookup exceeded its {}-second limit; retry with a larger --net-timeout",
            timeout.as_secs()
        )
    } else {
        "Could not resolve the requested dependencies".into()
    };
    if independent {
        context.push_str("; --continue-independent cannot skip a failed lookup");
    }
    error.context(context)
}

fn identity_label(identity: &empack_core::model::ResolvedIdentity) -> String {
    use empack_core::model::ResolvedIdentity;
    match identity {
        ResolvedIdentity::Provider(project) => crate::application::labels::project(project),
        ResolvedIdentity::Local(key) => format!("local:{}", key.as_str()),
        ResolvedIdentity::Url(key) => format!("url:{}", key.as_str()),
    }
}
async fn publish_update(
    session: &dyn Session,
    engine: &Engine,
    prepared: PreparedOperation,
    mode: ApplicationMode,
    output: UpdateOutput,
    mut report: UpdatePreviewReport,
) -> Result<()> {
    let view = prepared.view().update().context("Missing update preview")?;
    report.prepared(view)?;
    report.present(session, output)?;
    if output.json {
        if let Some(batch) = &view.batch
            && !batch.blocked.is_empty()
        {
            return Err(DependencyBatchIncomplete(batch.clone()).into());
        }
        return Ok(());
    }
    show_batch(session, view.batch.as_ref());
    session.display().status().message(&text::update_plan(
        view.selected.len(),
        view.changed_selections.len(),
    ));
    for (requested, canonical) in &view.bindings {
        if !view.selected.contains(canonical)
            || (view.selected.len() > 1 && !view.changed_selections.contains(canonical))
        {
            continue;
        }
        let label = if requested == canonical {
            requested.as_str().to_owned()
        } else {
            format!("{} -> {}", requested.as_str(), canonical.as_str())
        };
        session.display().status().info(&format!(
            "{label}: {}",
            if view.changed_selections.contains(canonical) {
                "will change"
            } else {
                "no change"
            },
        ));
    }
    for (key, pin) in &view.author_pin_changes {
        let version = match pin {
            empack_core::identity::PinSelector::ModrinthVersion(id) => id.to_string(),
            empack_core::identity::PinSelector::CurseForgeFile(id) => id.to_string(),
        };
        session
            .display()
            .status()
            .info(&format!("Pin {} to {version}", key.as_str()));
    }
    if !view.references.is_empty() {
        session.display().status().info(&format!(
            "File references: {} (contents are checked when acquired)",
            view.references.len(),
        ));
    }
    show_changes(session, &view.files)?;
    let mut details = None;
    if mode == ApplicationMode::Preview
        && let Some(batch) = &view.batch
        && !batch.blocked.is_empty()
    {
        report.finish(session, output);
        return Err(DependencyBatchIncomplete(batch.clone()).into());
    }
    let result = apply_in_mode(
        session,
        engine,
        prepared,
        "Update",
        mode,
        output.quiet,
        |receipt| {
            let ExecutionReceipt::Update(receipt) = receipt else {
                anyhow::bail!("Unexpected update receipt");
            };
            details = Some(text::update_details(
                receipt.selected.len(),
                receipt.changed_selections.len(),
                receipt.author_pin_changes.len(),
            ));
            Ok(text::checked(receipt.selected.len()))
        },
    )
    .await;
    // A partial receipt still describes completed work, even when apply returns
    // an error for the remaining groups. Keep its details separate from the
    // single-line status adapter, which deliberately escapes newlines.
    if let Some(details) = details {
        session.display().status().message(&details);
    }
    report.finish(session, output);
    result
}
pub(super) async fn publish_addition(
    session: &dyn Session,
    engine: &Engine,
    prepared: PreparedOperation,
) -> Result<()> {
    let view = prepared.view().add().context("Missing addition preview")?;
    show_batch(session, view.batch.as_ref());
    for key in &view.restored_roots {
        session.display().status().info(&format!(
            "Restore direct declaration {}; keep its exact retained selection and installed files",
            key.as_str()
        ));
    }
    for (key, previous) in &view.replaced {
        session.display().status().info(&format!(
            "Replace {}: {} ({})",
            key.as_str(),
            previous.title,
            identity_label(&previous.identity)
        ));
    }
    for unknown in &view.incomplete_evidence {
        session.display().status().warning(&format!(
            "Dependency evidence is incomplete for {}",
            unknown.as_str()
        ));
    }
    for (requested, canonical) in &view.bindings {
        if requested != canonical {
            session.display().status().info(&format!(
                "Use existing label {} for {}",
                canonical.as_str(),
                requested.as_str()
            ));
        }
    }
    if !view.references.is_empty() {
        session.display().status().info(&format!(
            "File references: {} (contents are checked when acquired)",
            view.references.len()
        ));
    }
    show_changes(session, &view.files)?;
    if session.config().app_config().dry_run {
        session.display().status().message(&format!(
            "Add preview: {}",
            counted(view.bindings.len(), "dependency", "dependencies")
        ));
    }
    apply(session, engine, prepared, "Addition", |receipt| {
        let ExecutionReceipt::Add(receipt) = receipt else {
            anyhow::bail!("Unexpected addition receipt");
        };
        Ok(format!(
            "Added {} {}",
            receipt.bindings.len(),
            if receipt.bindings.len() == 1 {
                "dependency"
            } else {
                "dependencies"
            }
        ))
    })
    .await
}

pub(super) fn ready(preparation: Preparation) -> Result<PreparedOperation> {
    match preparation {
        Preparation::Ready(value) => Ok(value),
        Preparation::NeedsInput(_) => {
            anyhow::bail!("Dependency publication still requires content decisions")
        }
    }
}
/// Record explicitly described, already present content. The engine verifies every selected
/// payload and backend owner before offering document changes; this host never installs bytes.
pub async fn adopt_observed(session: &dyn Session, request: AdoptObservedRequest) -> Result<()> {
    session.process().check_cancelled()?;
    let (invocation, project) = project_path(session)?;
    let engine = engine(session.config().app_config(), &invocation)?;
    let result = async {
        for (key, dependency) in request.group.dependencies() {
            session.display().status().info(&format!(
                "Record existing {}: {} ({}, {}, {})",
                key.as_str(),
                dependency.title,
                crate::application::labels::content(dependency.kind),
                identity_label(&dependency.identity),
                counted(dependency.files.as_slice().len(), "file", "files")
            ));
        }
        let prepared = ready(cancellable(session, engine.prepare(project, request)).await?)?;
        publish_adoption(session, &engine, prepared).await
    }
    .await;
    engine.shutdown().await;
    result
}
async fn publish_adoption(
    session: &dyn Session,
    engine: &Engine,
    prepared: PreparedOperation,
) -> Result<()> {
    let view = prepared
        .view()
        .adoption()
        .context("Missing adoption preview")?;
    for (requested, canonical) in &view.bindings {
        if requested != canonical {
            session.display().status().info(&format!(
                "Retain logical key {} for {}",
                canonical.as_str(),
                requested.as_str()
            ));
        }
    }
    adoption::describe(view, session.config().app_config().details, |line| {
        session.display().status().info(&line)
    });
    show_changes(session, &view.files)?;
    apply(session, engine, prepared, "Adoption", |receipt| {
        let ExecutionReceipt::AdoptObserved(receipt) = receipt else {
            anyhow::bail!("Unexpected adoption receipt");
        };
        Ok(format!(
            "Recorded {} ({})",
            counted(
                receipt.bindings.len(),
                "existing dependency",
                "existing dependencies"
            ),
            counted(
                receipt.publication.changed_files,
                "file change",
                "file changes"
            )
        ))
    })
    .await
}
/// Apply explicit logical selections; unknown dependency evidence requires its own policy.
pub async fn remove(session: &dyn Session, request: RemoveRequest) -> Result<()> {
    session.process().check_cancelled()?;
    let (invocation, project) = project_path(session)?;
    let engine = engine(session.config().app_config(), &invocation)?;
    let result = async {
        let prepared = ready(cancellable(session, engine.prepare(project, request)).await?)?;
        let view = prepared
            .view()
            .remove()
            .context("Missing removal preview")?;
        session.display().status().info(match view.mode {
            empack_core::removal::RemovalMode::ForgetRoots => {
                "Remove direct dependencies from empack.yml; keep installed files"
            }
            empack_core::removal::RemovalMode::RemoveContent => {
                "Remove selected dependencies and their managed files"
            }
        });
        for selected in &view.selected {
            let (label, tone) = match view.mode {
                empack_core::removal::RemovalMode::ForgetRoots => {
                    ("FORGET", crate::display::providers::StatusTone::Warning)
                }
                empack_core::removal::RemovalMode::RemoveContent => {
                    ("REMOVE", crate::display::providers::StatusTone::Error)
                }
            };
            session
                .display()
                .status()
                .labelled(label, &selected.title, tone);
            session
                .display()
                .status()
                .message(&format!("    ID: {}", selected.key.as_str()));
            if session.config().app_config().details {
                session.display().status().message(&format!(
                    "    Selection: {}",
                    identity_label(&selected.identity)
                ));
            }
        }
        for unknown in &view.incomplete_evidence {
            session.display().status().warning(&format!(
                "Dependency evidence is incomplete for {}",
                unknown.as_str()
            ));
        }
        show_changes(session, &view.files)?;
        apply(session, &engine, prepared, "Removal", |receipt| {
            let ExecutionReceipt::Remove(receipt) = receipt else {
                anyhow::bail!("Unexpected removal receipt");
            };
            Ok(text::removal(receipt.mode, receipt.selected.len()))
        })
        .await
    }
    .await;
    engine.shutdown().await;
    result
}
/// Publish a recorded or explicitly resolved synchronization with complete per-slot decisions.
pub async fn synchronize(session: &dyn Session, request: SyncRequest) -> Result<()> {
    synchronize_with_outcome(session, request).await.map(|_| ())
}
pub(super) async fn synchronize_with_outcome(
    session: &dyn Session,
    request: SyncRequest,
) -> Result<bool> {
    let label = synchronization_label(&request);
    synchronize_reported(session, request, false, |result| {
        if let Ok(view) = result {
            if !view.selection_intent.is_empty() {
                for change in &view.selection_intent {
                    let status = session.display().status();
                    status.labelled(if change.pinned { "PIN" } else { "UNPIN" }, &change.title, crate::display::providers::StatusTone::Info);
                    status.message(&format!("    Version: {}", crate::application::labels::pin(&change.version)));
                    status.message(&format!("    ID: {}", change.key.as_str()));
                    status.message(&if change.pinned {
                        "    Keep this exact selection; per-dependency automatic release preferences are removed.".into()
                    } else {
                        format!("    Preference for future updates: {}. Current selection is kept.", crate::application::labels::release_preference(change.automatic_policy.as_str()))
                    });
                }
            } else if !view.files.changes().is_empty() {
                session.display().status().info(&format!(
                    "{label}: {}",
                    counted(view.selected.len(), "dependency", "dependencies")
                ));
            }
            if !view.references.is_empty() {
                session.display().status().info(&format!(
                    "File references: {} (contents are checked when acquired)",
                    view.references.len()
                ));
            }
            show_changes(session, &view.files)?;
        }
        Ok(())
    })
    .await
}
fn synchronization_label(request: &SyncRequest) -> &'static str {
    match request {
        SyncRequest::Migration { .. } => "Runtime migration",
        SyncRequest::SelectionIntent { pinned: true, .. } => {
            "Pin current selections (removes per-dependency automatic preferences)"
        }
        SyncRequest::SelectionIntent { pinned: false, .. } => {
            "Remove pins and retain current selections"
        }
        _ => "Synchronization",
    }
}
/// Prepare once, report the real native result, then approve and execute that exact operation.
/// A structured preview has no confirmation/footer text mixed into stdout.
pub(super) async fn synchronize_reported(
    session: &dyn Session,
    request: SyncRequest,
    json: bool,
    present: impl FnOnce(Result<&crate::engine::api::SyncPreview, &anyhow::Error>) -> Result<()>,
) -> Result<bool> {
    ensure!(
        !json || session.config().app_config().dry_run,
        "Structured synchronization reports require --dry-run"
    );
    let operation_label = synchronization_label(&request);
    session.process().check_cancelled()?;
    let (invocation, project) = project_path(session)?;
    let engine = engine(session.config().app_config(), &invocation)?;
    let result = async {
        let prepared = match cancellable(session, engine.prepare(project, request))
            .await
            .and_then(ready)
        {
            Ok(prepared) => prepared,
            Err(error) => {
                if let Err(report_error) = present(Err(&error)) {
                    return Err(error.context(report_error));
                }
                return Err(error);
            }
        };
        let view = prepared
            .view()
            .sync()
            .context("Missing synchronization preview")?;
        present(Ok(view))?;
        let intent_count = view.selection_intent.len();
        if json || !approve(session, operation_label)? {
            return Ok(false);
        }
        execute_approved(session, &engine, prepared, operation_label, |receipt| {
            let ExecutionReceipt::Sync(receipt) = receipt else {
                anyhow::bail!("Unexpected synchronization receipt");
            };
            if receipt.publication.changed_files == 0 {
                return Ok(format!("{operation_label}: no file changes needed."));
            }
            Ok(format!(
                "{operation_label}: {} ({})",
                counted(
                    if intent_count == 0 {
                        receipt.project.lock().dependencies.len()
                    } else {
                        intent_count
                    },
                    "dependency",
                    "dependencies"
                ),
                counted(
                    receipt.publication.changed_files,
                    "file change",
                    "file changes"
                )
            ))
        })
        .await?;
        Ok(true)
    }
    .await;
    engine.shutdown().await;
    result
}

#[cfg(test)]
mod tests;

fn show_batch(session: &dyn Session, report: Option<&crate::engine::api::DependencyBatchReport>) {
    let Some(report) = report else {
        return;
    };
    if !report.independence_unverified.is_empty() {
        let keys = report
            .independence_unverified
            .iter()
            .map(|key| key.as_str().to_owned())
            .collect::<Vec<_>>();
        session
            .display()
            .status()
            .warning(&text::independence_unverified(&keys, false));
    }
    let labels = |indices: &[usize]| {
        indices
            .iter()
            .flat_map(|&index| report.requested[index].iter())
            .map(|key| key.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    for group in &report.successful {
        session
            .display()
            .status()
            .info(&format!("Ready dependency group: {}", labels(group)));
    }
    for group in &report.blocked {
        session.display().status().warning(&format!(
            "Keeping blocked dependency group {}: {}",
            labels(&group.requests),
            group.cause
        ));
    }
}
