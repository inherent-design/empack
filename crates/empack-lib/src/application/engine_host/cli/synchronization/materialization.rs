//! Explicit acquisition precedes the final native file preview and publication approval.
use super::*;
use crate::engine::{
    acquisition::{LocalFileRequest, acquire_local_file},
    build::{
        BuildAcquisitions,
        acquisition::{
            AcquisitionKey, AcquisitionNeed, AcquisitionReason, BuildAcquisitionResult,
            BuildContentSource,
        },
    },
    content::{ContentPool, InitialObservation},
    content::{cache::ContentCache, store::ContentStoreLimits},
    mrpack::LockedFileKey,
    providers::CatalogLimits,
    synchronization::suspension::{self, ResumedSync, SyncInputContext},
};

pub(super) struct SyncInputs {
    pub migration: bool,
    pub migration_output: Option<super::super::migration::MigrationOutput>,
    pub context: SyncInputContext,
    pub resumed: Option<ResumedSync>,
    pub files: Vec<String>,
    pub resolved: BTreeMap<LockedFileKey, crate::engine::mrpack::AcquiredBuildFile>,
}
impl SyncInputs {
    pub fn initial(context: SyncInputContext) -> Self {
        Self {
            migration: false,
            migration_output: None,
            context,
            resumed: None,
            files: Vec::new(),
            resolved: BTreeMap::new(),
        }
    }
}

pub(super) async fn publish(
    session: &dyn Session,
    project: ResolvedProject,
    resolution: Option<ResolvedProject>,
    materialize: bool,
    services: dependencies::AdditionServices,
    mut inputs: SyncInputs,
) -> Result<()> {
    let migration = inputs.migration;
    let structured = inputs
        .migration_output
        .as_ref()
        .is_some_and(|output| output.json);
    if !migration {
        show_retained_content(session, &project);
    }
    let evidence = SourceEvidencePolicy::Compatibility;
    let source_revision = inputs.context.revision();
    let (invocation, _) = project_path(session)?;
    let state = state_root(session.config().app_config(), &invocation)?;
    let supplied = parse_files(&project, &inputs.files, &invocation)?;
    let mut saved = inputs
        .resumed
        .as_mut()
        .map(|resumed| std::mem::take(&mut resumed.acquired));
    let mut resolved = std::mem::take(&mut inputs.resolved);
    if let Some(retained) = &mut saved {
        retained.append(&mut resolved);
    } else if !resolved.is_empty() {
        saved = Some(std::mem::take(&mut resolved));
    }
    let mut resumed = inputs.resumed.take();
    let request = if materialize {
        let mut pending = Vec::new();
        for (key, dependency) in &project.lock().dependencies {
            for file in dependency.files.as_slice() {
                let source = match &file.acquisition {
                    AcquisitionSpec::Url(urls) => BuildContentSource::Download(urls.clone()),
                    AcquisitionSpec::Provider {
                        pin,
                        slot,
                        alternatives,
                    } => BuildContentSource::Provider {
                        pin: pin.clone(),
                        slot: slot.clone(),
                        alternatives: alternatives.clone(),
                    },
                    AcquisitionSpec::Manual { pin, .. } => {
                        BuildContentSource::Manual { pin: pin.clone() }
                    }
                    AcquisitionSpec::ProviderArchiveMember { archive, member } => {
                        BuildContentSource::ProviderArchiveMember {
                            archive: archive.clone(),
                            member: member.clone(),
                        }
                    }
                    AcquisitionSpec::Local(_) | AcquisitionSpec::Embedded { .. } => continue,
                };
                if !structured {
                    session.display().status().info(&format!(
                        "Acquire and verify {} / {} ({} placements)",
                        key.as_str(),
                        file.slot.as_str(),
                        file.placements.as_slice().len()
                    ));
                }
                pending.push(AcquisitionNeed {
                    key: AcquisitionKey::Locked(LockedFileKey {
                        dependency: key.clone(),
                        slot: file.slot.clone(),
                    }),
                    reason: AcquisitionReason::MaterializedTarget,
                    expected: file.expected.clone(),
                    source,
                });
            }
        }
        if session.config().app_config().dry_run || pending.is_empty() {
            if session.config().app_config().dry_run && !structured {
                session.display().status().info("Materialization preview verifies resolved inputs without publishing project changes");
            }
            if let Some(content) = saved.take() {
                SyncRequest::AcquiredReferences {
                    source_revision: Some(source_revision),
                    resolution,
                    evidence,
                    content,
                }
            } else {
                SyncRequest::Recorded {
                    resolution,
                    evidence,
                }
            }
        } else {
            if !approve(session, "Remote content acquisition")? {
                return Ok(());
            }
            let cache = ContentCache::new(
                content_cache_root(session.config().app_config(), &invocation)?,
                ContentStoreLimits::default(),
            )?;
            let retained = saved.take().unwrap_or_default();
            let transfer = services.files.transfer;
            let acquired = scoped(
                session,
                governor(session.config().app_config()),
                move |mut scope| async move {
                    let mut acquired = BuildAcquisitions { locked: retained };
                    pending.retain(|need| match &need.key {
                        AcquisitionKey::Locked(key) => !acquired.locked.contains_key(key),
                    });
                    let mut total = acquired.retained_bytes()?;
                    ensure!(
                        total <= transfer.transfer_bytes,
                        "Retained synchronization exceeds byte allowance"
                    );
                    let mut pool =
                        ContentPool::owned(&mut scope, transfer.transfer_bytes - total).await?;
                    for (key, path) in supplied {
                        let need = pending
                            .iter()
                            .find(|need| need.key == AcquisitionKey::Locked(key.clone()))
                            .context("Supplied file is outside synchronization")?;
                        let content = acquire_local_file(
                            &mut scope,
                            LocalFileRequest {
                                source: path,
                                expected: need.expected.clone(),
                                maximum: transfer.file_bytes.min(transfer.transfer_bytes - total),
                                evidence,
                                initial: InitialObservation::RequireEvidence,
                            },
                        )
                        .await?;
                        total = total
                            .checked_add(content.content.lease().len())
                            .context("Sync byte count overflow")?;
                        acquired.locked.insert(
                            key,
                            crate::engine::mrpack::AcquiredBuildFile {
                                content: pool
                                    .consolidate_owned(&mut scope, content.content)
                                    .await?,
                                permissions: content.permissions,
                            },
                        );
                    }
                    pending.retain(|need| match &need.key {
                        AcquisitionKey::Locked(key) => !acquired.locked.contains_key(key),
                    });
                    let result = BuildAcquisitionResult { acquired, pending }
                        .acquire_cached(&cache, &mut scope, evidence, services.files.transfer)
                        .await?
                        .refresh_provider_locators(
                            &services.catalog,
                            &mut scope,
                            CatalogLimits {
                                deadline: services.files.transfer.deadline,
                                ..Default::default()
                            },
                        )
                        .await?
                        .acquire_http_with_archives(
                            &services.transport,
                            &mut scope,
                            evidence,
                            services.files.transfer,
                            services.files.archive,
                        )
                        .await?;
                    // Acquisition has explicit approval. Cache publication does not imply that
                    // the subsequent project publication succeeded or grant it any authority.
                    cache
                        .publish(
                            &mut scope,
                            result
                                .acquired
                                .locked
                                .values()
                                .map(|file| file.content.clone())
                                .collect(),
                        )
                        .await?;
                    Ok(result)
                },
            )
            .await?;
            if !acquired.pending.is_empty() {
                for need in &acquired.pending {
                    {
                        let AcquisitionKey::Locked(key) = &need.key;
                        session.display().status().warning(&format!(
                            "Synchronization input {}/{}",
                            key.dependency.as_str(),
                            key.slot.as_str()
                        ));
                    }
                }
                let count = acquired.pending.len();
                let context = inputs.context.clone();
                let prior = resumed.take().map(|value| value.saved);
                scoped(
                    session,
                    governor(session.config().app_config()),
                    move |mut scope| async move {
                        suspension::save_pending_sync(
                            &mut scope,
                            suspension::SyncRetentionRequest {
                                state,
                                context,
                                project,
                                migration,
                                acquired: acquired.acquired.locked,
                                policy: evidence,
                                prior,
                                limits: transfer,
                            },
                        )
                        .await
                    },
                )
                .await?;
                anyhow::bail!(
                    "Synchronization was not published: {count} references require supplied content; continuation was saved; use pending list, then pending show ID and pending resume ID --file DEPENDENCY/SLOT=PATH"
                );
            }
            SyncRequest::AcquiredReferences {
                source_revision: Some(source_revision),
                // Bind acquisition to the inspected intent and exact selections, including
                // when ordinary recorded synchronization needed no fresh resolution.
                resolution: Some(project),
                evidence,
                content: acquired.acquired.locked,
            }
        }
    } else if let Some(content) = saved.take() {
        SyncRequest::AcquiredReferences {
            source_revision: Some(source_revision),
            resolution,
            evidence,
            content,
        }
    } else {
        SyncRequest::Recorded {
            resolution,
            evidence,
        }
    };
    let request = if migration {
        let (resolution, evidence, content) = match request {
            SyncRequest::Recorded {
                resolution,
                evidence,
            } => (resolution, evidence, BTreeMap::new()),
            SyncRequest::AcquiredReferences {
                resolution,
                evidence,
                content,
                ..
            } => (resolution, evidence, content),
            _ => unreachable!("materialization prepares only recorded inputs"),
        };
        SyncRequest::Migration {
            source_revision,
            resolution: resolution.context("Migration requires its resolved candidate")?,
            evidence,
            content,
        }
    } else {
        request
    };
    let published = if let Some(output) = inputs.migration_output.take() {
        dependencies::synchronize_reported(session, request, output.json, |native| {
            output.present(session, native)
        })
        .await?
    } else {
        dependencies::synchronize_with_outcome(session, request).await?
    };
    if published && let Some(saved) = resumed.take().map(|value| value.saved) {
        scoped(
                session,
                governor(session.config().app_config()),
                move |mut scope| async move {
                    suspension::discard_pending_sync(&mut scope, saved).await
                },
            )
            .await?;
    }
    Ok(())
}

/// Missing required edges do not authorize deletion. Expose the exact retained selection
/// instead of implying that successful synchronization mirrors manifest membership.
fn show_retained_content(session: &dyn Session, project: &ResolvedProject) {
    let retained = retained_without_required_path(project);
    if retained.is_empty() {
        return;
    }
    let status = session.display().status();
    status.warning(&format!(
        "Keeping {} locked {} without a recorded requirement from the manifest:",
        retained.len(),
        if retained.len() == 1 {
            "dependency"
        } else {
            "dependencies"
        }
    ));
    let shown = if session.config().app_config().details {
        retained.len()
    } else {
        retained.len().min(5)
    };
    for key in retained.iter().take(shown) {
        let dependency = &project.lock().dependencies[*key];
        let title = if dependency.title.is_empty() {
            key.as_str()
        } else {
            &dependency.title
        };
        status.message(&format!(
            "    {} (ID: {})",
            crate::terminal::display_line(title),
            key.as_str()
        ));
    }
    if shown < retained.len() {
        status.message(&format!(
            "    {} more; use --details to list all retained selections.",
            retained.len() - shown
        ));
    }
    status.message("These files remain in builds. Sync does not remove locked content when you remove a manifest entry.");
    status.message("To remove one, run empack remove ID. Required dependencies and incomplete dependency evidence are checked before deletion.");
}

pub(super) fn retained_without_required_path(project: &ResolvedProject) -> Vec<&DependencyKey> {
    let mut reachable = BTreeSet::new();
    let mut pending: Vec<_> = project.intent().roots.keys().collect();
    while let Some(key) = pending.pop() {
        if reachable.insert(key)
            && let Some(required) = project.lock().required_edges.get(key)
        {
            pending.extend(required);
        }
    }
    project
        .lock()
        .dependencies
        .keys()
        .filter(|key| !reachable.contains(key))
        .collect()
}

fn parse_files(
    project: &ResolvedProject,
    files: &[String],
    invocation: &Path,
) -> Result<BTreeMap<LockedFileKey, PathBuf>> {
    ensure!(
        files.len() <= 128,
        "At most 128 synchronization associations are allowed"
    );
    let mut selected = BTreeMap::new();
    for value in files {
        let (selector, path) = value
            .split_once('=')
            .context("Synchronization association must be DEPENDENCY/SLOT=PATH")?;
        ensure!(!path.is_empty(), "Missing synchronization source path");
        let mut matches = Vec::new();
        for (key, dependency) in &project.lock().dependencies {
            for file in dependency.files.as_slice() {
                if selector == format!("{}/{}", key.as_str(), file.slot.as_str()) {
                    ensure!(
                        !matches!(
                            file.acquisition,
                            AcquisitionSpec::Local(_) | AcquisitionSpec::Embedded { .. }
                        ),
                        "Cannot replace an authored source with a synchronization association"
                    );
                    matches.push(LockedFileKey {
                        dependency: key.clone(),
                        slot: file.slot.clone(),
                    });
                }
            }
        }
        ensure!(
            matches.len() == 1,
            "Synchronization association must select one exact dependency/slot"
        );
        ensure!(
            selected
                .insert(
                    matches.pop().unwrap(),
                    absolute(invocation, Path::new(path))
                )
                .is_none(),
            "Repeated synchronization association"
        );
    }
    Ok(selected)
}
