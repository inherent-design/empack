//! Explicit snapshot and enrolled-release installation without author resolution.
use super::*;
use crate::{
    application::cli::InstanceCommand,
    engine::{
        api::{InstallInstanceRequest, OperationPreview},
        instance::{
            ChoiceSelection, InstanceAction, InstanceLayout, InstanceSide, SelectedRelease,
        },
        release::{DecodedRelease, trust::SelectedSnapshot},
    },
};
use std::collections::BTreeMap;
mod prelaunch;
mod repreparation;
mod text;

async fn install(session: &dyn Session, command: InstanceCommand) -> Result<()> {
    install_with_transport(
        session,
        command,
        crate::engine::acquisition::HttpAcquisition::new()?,
    )
    .await
}
async fn install_with_transport(
    session: &dyn Session,
    command: InstanceCommand,
    transport: crate::engine::acquisition::HttpAcquisition,
) -> Result<()> {
    let require_subscription = matches!(
        &command,
        InstanceCommand::Ensure {
            require_subscription: true,
            ..
        }
    );
    let ensure_current = matches!(command, InstanceCommand::Ensure { .. });
    let mode = if matches!(&command, InstanceCommand::Update { apply: false, .. }) {
        ApplicationMode::Preview
    } else if matches!(&command, InstanceCommand::Update { .. }) {
        ApplicationMode::for_action(session.config().app_config())
    } else {
        ApplicationMode::Apply
    };
    let subscribed = matches!(command, InstanceCommand::Update { .. });
    let channel_file = match &command {
        InstanceCommand::Update { channel_file, .. } => channel_file.clone(),
        _ => None,
    };
    let (release, sha256, side, layout, choices, files, conflicts) = match command {
        InstanceCommand::Install {
            conflicts,
            release,
            sha256,
            side,
            layout,
            choices,
            files,
        }
        | InstanceCommand::Ensure {
            require_subscription: _,
            conflicts,
            release,
            sha256,
            side,
            layout,
            choices,
            files,
        } => (
            Some(release),
            Some(sha256),
            side,
            layout,
            choices,
            files,
            conflicts,
        ),
        InstanceCommand::Update {
            apply: _,
            channel_file: _,
            conflicts,
            release,
            side,
            layout,
            choices,
            files,
        } => (release, None, side, layout, choices, files, conflicts),
        _ => anyhow::bail!("Expected an instance installation request"),
    };
    let (invocation, root) = project_path(session)?;
    show_directory(session, &root);
    let installed = inspect_optional(
        session,
        root.clone(),
        state_root(session.config().app_config(), &invocation)?,
    )
    .await?;
    let layout = layout
        .map(|value| match value.as_str() {
            "game" => Ok(InstanceLayout::Game),
            "prism" => Ok(InstanceLayout::Prism),
            _ => anyhow::bail!("Instance layout must be game or prism"),
        })
        .transpose()?;
    let (side, layout) = environment(
        side.as_deref(),
        layout,
        installed.as_ref().map(|(record, _)| record),
    )?;
    if let Some((record, decoded)) = &*installed {
        session
            .display()
            .status()
            .message(&text::installed(record, decoded));
    } else {
        session.display().status().info(&text::first(side, layout));
    }
    let selected = release.map(|path| absolute(&invocation, &path));
    // An applying channel journey announces its authenticated offer before preparation.
    // Other paths announce the effective prepared identity with the file plan.
    let show_selected_identity =
        !(subscribed && selected.is_none() && mode == ApplicationMode::Apply);
    ensure!(
        selected.is_none() || channel_file.is_none(),
        crate::application::cli::CommandInputRequired(
            "Select a local release or --channel-file, not both"
        )
    );
    let assets = selected
        .as_ref()
        .and_then(|path| path.parent())
        .map(Path::to_owned);
    let mut local_files = BTreeMap::new();
    for input in files {
        let (key, path) = input
            .split_once('=')
            .context("File association must be KEY=PATH")?;
        ensure!(
            !key.is_empty() && !path.is_empty(),
            "File association must name a key and path"
        );
        ensure!(
            local_files
                .insert(key.to_owned(), absolute(&invocation, Path::new(path)))
                .is_none(),
            "Duplicate file association"
        );
    }
    let choices = choices
        .into_iter()
        .map(|input| {
            let (key, value) = input.rsplit_once('=').context("Choice must be KEY=VALUE")?;
            Ok(ChoiceSelection {
                key: key.into(),
                value: value.into(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let conflicts = conflict_resolutions(conflicts, &invocation)?;
    let selected_offer = if subscribed && selected.is_none() {
        let Some(floor) = select_update_offer(
            session,
            &invocation,
            &root,
            channel_file,
            transport.clone(),
            mode,
        )
        .await?
        else {
            return Ok(());
        };
        Some(floor)
    } else {
        None
    };
    let version = crate::engine::compatibility_version();
    let version = semver::Version::parse(version)?;
    enum ReleaseInput {
        Snapshot(Box<crate::engine::runtime::RetainedOutput<DecodedRelease>>),
        Subscribed(
            crate::engine::runtime::RetainedOutput<
                std::sync::Arc<crate::engine::instance::subscription::SubscribedRelease>,
            >,
        ),
    }
    let input = if subscribed {
        let version = version.clone();
        let selected_root = root.clone();
        let state = state_root(session.config().app_config(), &invocation)?;
        let proof = initialize::discover(session, move |mut scope| async move {
            let Some(selected) = selected else {
                let expected = selected_offer.context("No selected publisher update offer")?;
                return crate::engine::instance::subscription::fetch_release(
                    &mut scope,
                    selected_root,
                    state,
                    &transport,
                    version,
                    expected,
                )
                .await;
            };
            let work = scope.spawn_blocking(
                ResourceRequest {
                    jobs: 1,
                    memory_bytes: 128 << 20,
                    open_files: 16,
                    ..Default::default()
                },
                ResourceRequest {
                    memory_bytes: 64 << 20,
                    ..Default::default()
                },
                move |cancel| {
                    let bytes =
                        crate::engine::release::trust::read_release_envelope(&selected, &cancel)?;
                    crate::engine::instance::subscription::select_release(
                        &selected_root,
                        &bytes,
                        &version,
                        crate::engine::publication::RecoveryReader::new(state),
                        &cancel,
                    )
                },
            )?;
            scope.accept(work.wait().await?)?.transpose()
        })
        .await?;
        ReleaseInput::Subscribed(proof.map(std::sync::Arc::new))
    } else {
        let selected = selected.context("Snapshot requires a local release descriptor")?;
        let decoded = initialize::discover(session, move |mut scope| async move {
            let mut resources = operation_resources().capture;
            resources.scratch_bytes = 0;
            let work =
                scope.spawn_blocking(resources, operation_resources().prepared, move |cancel| {
                    DecodedRelease::read(&selected, &cancel)
                })?;
            scope.accept(work.wait().await?)?.transpose()
        })
        .await?;
        ReleaseInput::Snapshot(Box::new(decoded))
    };
    // Retain the exact snapshot or subscribed proof; a retry never reselects an offer.
    let request = || -> Result<InstallInstanceRequest> {
        let release = match &input {
            ReleaseInput::Snapshot(decoded) => SelectedRelease::Snapshot(SelectedSnapshot::select(
                decoded.bytes(),
                sha256
                    .as_deref()
                    .context("Snapshot requires an expected digest")?,
                &version,
            )?),
            ReleaseInput::Subscribed(proof) => {
                SelectedRelease::Subscribed(std::sync::Arc::clone(proof))
            }
        };
        Ok(InstallInstanceRequest {
            require_subscription,
            conflicts: conflicts.clone(),
            action: if ensure_current {
                crate::engine::instance::InstanceAction::Ensure
            } else {
                crate::engine::instance::InstanceAction::Apply
            },
            layout: Some(layout),
            release,
            side,
            choices: choices.clone(),
            supplied: BTreeMap::new(),
            local_files: local_files.clone(),
            assets: assets.clone(),
        })
    };
    let mut retry =
        repreparation::Repreparation::capture(session, &root, layout == InstanceLayout::Prism)
            .await?;
    let engine = engine(session.config().app_config(), &invocation)?;
    let result = async {
        loop {
            session.process().check_cancelled()?;
            let attempt = async {
                let Some(prepared) = require_instance_ready(
                    session,
                    &engine,
                    cancellable(session, engine.prepare(root.clone(), request()?)).await?,
                    mode,
                    show_selected_identity,
                )
                .await?
                else {
                    return Ok(());
                };
                let OperationPreview::Instance(view) = prepared.view() else {
                    anyhow::bail!("Unexpected instance preview");
                };
                retry.bind(session, &root, &view.record).await?;
                retry.check_downloads(&view.downloads)?;
                apply_in_mode(
                    session,
                    &engine,
                    prepared,
                    "Instance content",
                    mode,
                    false,
                    |receipt| {
                        let ExecutionReceipt::Instance(receipt) = receipt else {
                            anyhow::bail!("Unexpected instance receipt");
                        };
                        Ok(text::completed(&receipt.record, &receipt.release_version))
                    },
                )
                .await
            }
            .await;
            match attempt {
                Err(error) if retry.retry(session, &root, &error).await? => continue,
                Err(error) => return Err(retry.explain(error)),
                Ok(()) => return Ok(()),
            }
        }
    }
    .await;
    engine.shutdown().await;
    result
}

pub(in crate::application) async fn dispatch(
    session: &dyn Session,
    command: InstanceCommand,
) -> Result<()> {
    match command {
        InstanceCommand::RecoverRuntime {
            acknowledge_stopped,
        } => {
            ensure!(
                acknowledge_stopped,
                "Confirm that the runtime and all descendants have stopped"
            );
            let (invocation, root) = project_path(session)?;
            let engine = engine(session.config().app_config(), &invocation)?;
            let result = async {
                let Preparation::Ready(prepared) = cancellable(session, engine.prepare(root, crate::engine::api::AcknowledgeStoppedRuntime)).await? else { anyhow::bail!("Unexpected runtime recovery input") };
                session.display().status().info("Clear the interrupted runtime marker after confirming all game/runtime processes have stopped");
                apply(session, &engine, prepared, "Runtime recovery", |receipt| {
                    ensure!(matches!(receipt, ExecutionReceipt::RuntimeRecovered(_)), "Unexpected runtime recovery receipt");
                    Ok("Cleared interrupted runtime evidence".into())
                }).await
            }.await;
            engine.shutdown().await;
            result
        }
        InstanceCommand::Launch {
            server,
            java_runtime,
            command,
            check_updates,
            allow_offline,
        } => {
            let (expected_release, reprepared) = if check_updates {
                let Some((release, used)) =
                    prelaunch::update(session, allow_offline, server).await?
                else {
                    return Ok(());
                };
                (Some(release), used)
            } else {
                (None, false)
            };
            launch(
                session,
                command,
                expected_release,
                server,
                java_runtime,
                reprepared,
            )
            .await
        }
        command @ (InstanceCommand::Subscribe { .. }
        | InstanceCommand::Trust { .. }
        | InstanceCommand::CheckUpdates { .. }) => subscription(session, command).await.map(|_| ()),
        command @ (InstanceCommand::Install { .. }
        | InstanceCommand::Ensure { .. }
        | InstanceCommand::Update { .. }) => install(session, command).await,
        InstanceCommand::Check(options) => super::checking::instance_check(session, options).await,
        InstanceCommand::Inspect => {
            let (invocation, root) = project_path(session)?;
            let state = state_root(session.config().app_config(), &invocation)?;
            let inspected = inspect(session, root, None, state).await?;
            let (record, release) = &*inspected;
            session
                .display()
                .status()
                .message(&text::inspect(record, &release.document().version));
            Ok(())
        }
        InstanceCommand::Options {
            conflicts,
            choices,
            assets,
            files,
        } => {
            if choices.is_empty() {
                ensure!(
                    assets.is_none()
                        && files.is_empty()
                        && conflicts.preserve.is_empty()
                        && conflicts.replace.is_empty()
                        && conflicts.merge.is_empty(),
                    "Supply --choice to change instance options"
                );
                let (invocation, root) = project_path(session)?;
                let state = state_root(session.config().app_config(), &invocation)?;
                let inspected = inspect(session, root, None, state).await?;
                let (record, release) = &*inspected;
                if release.document().choices.is_empty() {
                    session
                        .display()
                        .status()
                        .message("No configurable options in this release.");
                }
                for definition in &release.document().choices {
                    let selected = record
                        .choices
                        .iter()
                        .find(|choice| choice.key == definition.key)
                        .context("Installed choice is missing")?;
                    session.display().status().info(&format!(
                        "{}={} (available: {})",
                        definition.key,
                        selected.value,
                        definition.alternatives.join(", ")
                    ));
                    if let Some(description) = &definition.description {
                        session.display().status().info(description);
                    }
                }
                Ok(())
            } else {
                maintain(
                    session,
                    InstanceAction::ChangeChoices,
                    None,
                    assets,
                    files,
                    choices,
                    conflicts,
                )
                .await
            }
        }
        InstanceCommand::Repair {
            assets,
            files,
            conflicts,
        } => {
            maintain(
                session,
                InstanceAction::Repair,
                None,
                assets,
                files,
                Vec::new(),
                conflicts,
            )
            .await
        }
        InstanceCommand::Rollback {
            conflicts,
            release,
            assets,
            files,
            choices,
        } => {
            maintain(
                session,
                InstanceAction::Rollback,
                Some(release),
                assets,
                files,
                choices,
                conflicts,
            )
            .await
        }
    }
}
async fn inspect(
    session: &dyn Session,
    root: PathBuf,
    release: Option<String>,
    state: PathBuf,
) -> Result<
    crate::engine::runtime::RetainedOutput<(
        crate::engine::instance::InstanceRecord,
        DecodedRelease,
    )>,
> {
    initialize::discover(session, move |mut scope| async move {
        let mut resources = operation_resources().capture;
        resources.scratch_bytes = 0;
        let work =
            scope.spawn_blocking(resources, operation_resources().prepared, move |cancel| {
                crate::engine::instance::inspect(
                    &root,
                    release.as_deref(),
                    crate::engine::publication::RecoveryReader::new(state),
                    SnapshotLimits::default(),
                    &cancel,
                )
            })?;
        scope.accept(work.wait().await?)?.transpose()
    })
    .await
}
async fn maintain(
    session: &dyn Session,
    action: InstanceAction,
    release: Option<String>,
    assets: Option<PathBuf>,
    files: Vec<String>,
    choices: Vec<String>,
    conflicts: crate::application::cli::InstanceConflictArgs,
) -> Result<()> {
    let (invocation, root) = project_path(session)?;
    show_directory(session, &root);
    let state = state_root(session.config().app_config(), &invocation)?;
    let inspected = inspect(session, root.clone(), release, state).await?;
    let (record, decoded) = &*inspected;
    let version = crate::engine::compatibility_version();
    let selected = SelectedSnapshot::select(
        decoded.bytes(),
        decoded.id(),
        &semver::Version::parse(version)?,
    )?;
    let mut local_files = BTreeMap::new();
    for input in files {
        let (key, path) = input
            .split_once('=')
            .context("File association must be KEY=PATH")?;
        ensure!(
            !path.is_empty() && decoded.document().files.iter().any(|file| file.key == key),
            "File association must name an exact release file and host path"
        );
        ensure!(
            local_files
                .insert(key.to_owned(), absolute(&invocation, Path::new(path)))
                .is_none(),
            "Duplicate file association"
        );
    }
    let choices = choices
        .into_iter()
        .map(|input| {
            let (key, value) = input.rsplit_once('=').context("Choice must be KEY=VALUE")?;
            Ok(ChoiceSelection {
                key: key.into(),
                value: value.into(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let request = InstallInstanceRequest {
        require_subscription: false,
        conflicts: conflict_resolutions(conflicts, &invocation)?,
        action,
        layout: None,
        release: SelectedRelease::Snapshot(selected),
        side: record.side,
        choices,
        supplied: BTreeMap::new(),
        local_files,
        assets: assets.map(|path| absolute(&invocation, &path)),
    };
    let engine = engine(session.config().app_config(), &invocation)?;
    let result = async {
        let Some(prepared) = require_instance_ready(
            session,
            &engine,
            cancellable(session, engine.prepare(root, request)).await?,
            ApplicationMode::Apply,
            true,
        )
        .await?
        else {
            return Ok(());
        };
        apply(
            session,
            &engine,
            prepared,
            "Instance maintenance",
            |receipt| {
                let ExecutionReceipt::Instance(receipt) = receipt else {
                    anyhow::bail!("Unexpected instance receipt");
                };
                Ok(text::completed(&receipt.record, &receipt.release_version))
            },
        )
        .await
    }
    .await;
    engine.shutdown().await;
    result
}

/// Acquisition only; signature/enrollment/floor verification belongs to native preparation.
async fn observation_request(
    session: &dyn Session,
    invocation: &Path,
    root: &Path,
    envelope: Option<PathBuf>,
    transport: crate::engine::acquisition::HttpAcquisition,
) -> Result<crate::engine::api::SubscriptionRequest> {
    let path = envelope.map(|path| absolute(invocation, &path));
    let selected_root = root.to_path_buf();
    let state = state_root(session.config().app_config(), invocation)?;
    let bytes = initialize::discover(session, move |mut scope| async move {
        let Some(path) = path else {
            let record = read_subscription(&mut scope, selected_root, state).await?;
            // Revoked enrollment must fail before issuing a request.
            record.trust()?;
            return transport
                .publisher_metadata(&mut scope, &record.url, 48 << 10, Duration::from_secs(30))
                .await;
        };
        let work = scope.spawn_blocking(
            ResourceRequest {
                jobs: 1,
                memory_bytes: 1 << 20,
                open_files: 8,
                ..Default::default()
            },
            ResourceRequest {
                memory_bytes: 128 << 10,
                ..Default::default()
            },
            move |cancel| crate::engine::release::trust::read_channel_envelope(&path, &cancel),
        )?;
        scope.accept(work.wait().await?)?.transpose()
    })
    .await?;
    let version = crate::engine::compatibility_version();
    Ok(crate::engine::api::SubscriptionRequest::Observe {
        envelope: bytes.iter().copied().collect(),
        engine: semver::Version::parse(version)?,
    })
}

/// None stops before release acquisition: either a complete offer-only preview or declined approval.
async fn select_update_offer(
    session: &dyn Session,
    invocation: &Path,
    root: &Path,
    channel_file: Option<PathBuf>,
    transport: crate::engine::acquisition::HttpAcquisition,
    mode: ApplicationMode,
) -> Result<Option<crate::engine::release::trust::SequenceFloor>> {
    let request = observation_request(session, invocation, root, channel_file, transport).await?;
    let engine = engine(session.config().app_config(), invocation)?;
    let result = async {
        let Preparation::Ready(prepared) =
            cancellable(session, engine.prepare(root.to_path_buf(), request)).await?
        else {
            anyhow::bail!("Unexpected update offer input request")
        };
        let OperationPreview::Subscription(view) = prepared.view() else {
            anyhow::bail!("Unexpected update offer preview")
        };
        let floor = view
            .record
            .floor
            .clone()
            .context("Verified update offer has no floor")?;
        if mode == ApplicationMode::Preview {
            if view.previous_floor.as_ref() == Some(&floor) {
                return Ok(Some(floor));
            }
            let channel = view.record.authenticated_channel(&semver::Version::parse(
                crate::engine::compatibility_version(),
            )?)?;
            session.display().status().message(&text::offer_preview(
                &channel.document().release.id,
                channel.document().sequence,
                session.config().app_config().dry_run,
            ));
            return Ok(None);
        }
        show_offer(session, &view.record)?;
        if !approve(session, "Update offer")? {
            return Ok(None);
        }
        execute_approved(session, &engine, prepared, "Update offer", |receipt| {
            ensure!(
                matches!(receipt, ExecutionReceipt::Subscription(_)),
                "Unexpected update offer receipt"
            );
            Ok("Update offer saved".into())
        })
        .await?;
        Ok(Some(floor))
    }
    .await;
    engine.shutdown().await;
    result
}

async fn subscription(session: &dyn Session, command: InstanceCommand) -> Result<bool> {
    subscription_with_transport(
        session,
        command,
        crate::engine::acquisition::HttpAcquisition::new()?,
    )
    .await
}
async fn subscription_with_transport(
    session: &dyn Session,
    command: InstanceCommand,
    transport: crate::engine::acquisition::HttpAcquisition,
) -> Result<bool> {
    let observing = matches!(&command, InstanceCommand::CheckUpdates { .. });
    use crate::engine::api::SubscriptionRequest;
    use ed25519_dalek::VerifyingKey;
    let keys = |values: Vec<String>| -> Result<Vec<VerifyingKey>> {
        values
            .into_iter()
            .map(|value| {
                ensure!(
                    value.len() == 64
                        && value
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
                    "Publisher public keys require 64 lowercase hexadecimal characters"
                );
                let mut bytes = [0; 32];
                for (index, pair) in value.as_bytes().as_chunks::<2>().0.iter().enumerate() {
                    bytes[index] = u8::from_str_radix(std::str::from_utf8(pair)?, 16)?;
                }
                Ok(VerifyingKey::from_bytes(&bytes)?)
            })
            .collect()
    };
    let (invocation, root) = project_path(session)?;
    show_directory(session, &root);
    let request = match command {
        InstanceCommand::Subscribe {
            pack,
            channel,
            url,
            keys: values,
        } => SubscriptionRequest::Enroll {
            pack,
            channel,
            url,
            keys: keys(values)?,
        },
        InstanceCommand::Trust { keys: values, .. } => SubscriptionRequest::ReplaceKeys {
            keys: keys(values)?,
        },
        InstanceCommand::CheckUpdates { envelope } => {
            observation_request(session, &invocation, &root, envelope, transport).await?
        }
        _ => anyhow::bail!("Expected a subscription command"),
    };
    let engine = engine(session.config().app_config(), &invocation)?;
    let result = async {
        let Preparation::Ready(prepared) =
            cancellable(session, engine.prepare(root, request)).await?
        else {
            anyhow::bail!("Unexpected subscription input request")
        };
        let OperationPreview::Subscription(view) = prepared.view() else {
            anyhow::bail!("Unexpected subscription preview")
        };
        let fingerprints = keys(view.record.keys.clone())?
            .iter()
            .map(crate::engine::release::trust::key_id)
            .collect::<Vec<_>>();
        let origin = reqwest::Url::parse(&view.record.url)?
            .origin()
            .ascii_serialization();
        session.display().status().message(&text::publisher(
            &view.record,
            &origin,
            &fingerprints,
            observing,
        ));
        if observing {
            show_offer(session, &view.record)?;
        }
        let label = if observing {
            "Update offer"
        } else {
            "Publisher settings"
        };
        if !approve(session, label)? {
            return Ok(false);
        }
        execute_approved(session, &engine, prepared, label, |receipt| {
            let ExecutionReceipt::Subscription(receipt) = receipt else {
                anyhow::bail!("Unexpected subscription receipt")
            };
            Ok(format!(
                "Saved {} for {} / {}",
                if observing {
                    "update offer"
                } else {
                    "publisher settings"
                },
                receipt.record.pack,
                receipt.record.channel
            ))
        })
        .await?;
        Ok(true)
    }
    .await;
    engine.shutdown().await;
    result
}

fn show_offer(
    session: &dyn Session,
    record: &crate::engine::instance::subscription::SubscriptionRecord,
) -> Result<()> {
    let channel = record.authenticated_channel(&semver::Version::parse(
        crate::engine::compatibility_version(),
    )?)?;
    session.display().status().message(&text::offer(
        &channel.document().release.id,
        channel.document().sequence,
    ));
    Ok(())
}

async fn read_subscription(
    scope: &mut crate::engine::runtime::WorkScope,
    root: PathBuf,
    state: PathBuf,
) -> Result<crate::engine::runtime::RetainedOutput<crate::engine::api::SubscriptionRecord>> {
    let work = scope.spawn_blocking(
        ResourceRequest {
            jobs: 1,
            memory_bytes: 1 << 20,
            open_files: 8,
            ..Default::default()
        },
        ResourceRequest {
            memory_bytes: 128 << 10,
            ..Default::default()
        },
        move |cancel| {
            crate::engine::instance::subscription::inspect(
                &root,
                crate::engine::publication::RecoveryReader::new(state),
                &cancel,
            )
        },
    )?;
    scope.accept(work.wait().await?)?.transpose()
}

async fn launch(
    session: &dyn Session,
    command: Vec<std::ffi::OsString>,
    expected_release: Option<String>,
    server: bool,
    java_runtime: bool,
    reprepared: bool,
) -> Result<()> {
    let (invocation, root) = project_path(session)?;
    let mut args = command.into_iter();
    let program = PathBuf::from(
        args.next()
            .context("Select a local runtime program after --")?,
    );
    let program = if program.is_absolute() || program.components().count() > 1 {
        absolute(&invocation, &program)
    } else {
        let found = session
            .process()
            .find_program(
                program
                    .to_str()
                    .context("Runtime program name is not UTF-8; use an absolute path")?,
            )
            .context("Runtime executable was not found on PATH")?;
        absolute(&invocation, Path::new(&found))
    };
    let installed = inspect(
        session,
        root.clone(),
        None,
        state_root(session.config().app_config(), &invocation)?,
    )
    .await?;
    let initial = installed.0.clone();
    let expected_release = Some(expected_release.unwrap_or_else(|| initial.release.clone()));
    drop(installed);
    let mut retry = repreparation::Repreparation::capture(
        session,
        &root,
        initial.layout == InstanceLayout::Prism,
    )
    .await?;
    retry.inherit_used(reprepared);
    retry.bind(session, &root, &initial).await?;
    let engine = engine(session.config().app_config(), &invocation)?;
    let result = async {
        loop {
            session.process().check_cancelled()?;
            let attempt = async {
                let Preparation::Ready(prepared) = cancellable(
                    session,
                    engine.prepare(
                        root.clone(),
                        crate::engine::api::LaunchInstanceRequest {
                            server,
                            java_runtime,
                            expected_release: expected_release.clone(),
                            program: program.clone(),
                            arguments: args.clone().collect(),
                        },
                    ),
                )
                .await?
                else {
                    anyhow::bail!("Instance launch requires input")
                };
                let OperationPreview::Launch(view) = prepared.view() else {
                    anyhow::bail!("Unexpected launch preview")
                };
                retry.bind(session, &root, &view.record).await?;
                session.display().status().info(&format!(
                    "Run {} against completed release {}",
                    view.program.display(),
                    view.record.release
                ));
                apply(session, &engine, prepared, "Instance launch", |receipt| {
                    let ExecutionReceipt::Launch(receipt) = receipt else {
                        anyhow::bail!("Unexpected runtime receipt")
                    };
                    require_runtime_success(receipt.status)?;
                    Ok(format!("Runtime completed for release {}", receipt.release))
                })
                .await
            }
            .await;
            match attempt {
                Err(error) if retry.retry(session, &root, &error).await? => continue,
                Err(error) => return Err(retry.explain(error)),
                Ok(()) => return Ok(()),
            }
        }
    }
    .await;
    engine.shutdown().await;
    result
}

fn require_runtime_success(status: std::process::ExitStatus) -> Result<()> {
    ensure!(
        status.success(),
        super::super::process_runtime::RuntimeExit(status)
    );
    Ok(())
}

fn conflict_resolutions(
    args: crate::application::cli::InstanceConflictArgs,
    invocation: &Path,
) -> Result<Vec<crate::engine::instance::ConflictResolution>> {
    use crate::engine::instance::{ConflictChoice, ConflictResolution};
    let mut decisions: Vec<_> = args
        .preserve
        .into_iter()
        .map(|destination| ConflictResolution {
            destination,
            choice: ConflictChoice::Preserve,
        })
        .chain(
            args.replace
                .into_iter()
                .map(|destination| ConflictResolution {
                    destination,
                    choice: ConflictChoice::Replace,
                }),
        )
        .collect();
    for input in args.merge {
        let (destination, file) = input
            .split_once('=')
            .context("Merge selection must be PATH=FILE")?;
        ensure!(
            !destination.is_empty() && !file.is_empty(),
            "Merge requires a destination and a local file"
        );
        decisions.push(ConflictResolution {
            destination: destination.into(),
            choice: ConflictChoice::Merge {
                file: absolute(invocation, Path::new(file)),
            },
        });
    }
    Ok(decisions)
}

pub(super) fn report_requirements(
    session: &dyn Session,
    needs: &[crate::engine::api::InstanceInputRequirement],
) {
    for need in needs {
        session.display().status().warning(&format!(
            "Missing instance file {}: {} bytes, SHA-256 {}; associate with --file {}=PATH",
            need.key, need.bytes, need.sha256, need.key
        ));
    }
}
async fn require_instance_ready(
    session: &dyn Session,
    engine: &Engine,
    preparation: Preparation,
    mode: ApplicationMode,
    show_identity: bool,
) -> Result<Option<crate::engine::api::PreparedOperation>> {
    let view = match &preparation {
        Preparation::Ready(prepared) => prepared.view(),
        Preparation::NeedsInput(pending) => pending.view(),
    };
    let OperationPreview::Instance(view) = view else {
        anyhow::bail!("Unexpected instance preview");
    };
    session
        .display()
        .status()
        .message(&text::plan(view, show_identity));
    match preparation {
        Preparation::Ready(prepared) => Ok(Some(prepared)),
        Preparation::NeedsInput(pending) => {
            let OperationPreview::Instance(view) = pending.view() else {
                anyhow::bail!("Unexpected instance input request")
            };
            report_requirements(session, &view.manual);
            ensure!(
                mode != ApplicationMode::Preview,
                crate::application::cli::CommandInputRequired(
                    "Installation needs manual files; supply --file KEY=PATH and preview again, or use --apply to save waiting work"
                )
            );
            if !approve(session, "Save pending instance")? {
                return Ok(None);
            }
            save_pending(session, engine, *pending).await?;
            unreachable!()
        }
    }
}
pub(super) async fn save_pending(
    session: &dyn Session,
    engine: &Engine,
    pending: crate::engine::api::PreparationContinuation,
) -> Result<()> {
    let saved = cancellable(session, engine.suspend_instance(pending, None)).await?;
    session.display().status().info(&format!(
        "Saved installation with {} verified files.\nResume: empack pending resume {}",
        saved.retained_files,
        saved.saved.identity()
    ));
    anyhow::bail!("Instance was not applied; exact manual inputs remain pending")
}
pub(super) async fn resume_instance_selected(
    session: &dyn Session,
    files: Vec<String>,
    expected: &str,
) -> Result<()> {
    let (invocation, root) = project_path(session)?;
    let mut associations = BTreeMap::new();
    for file in files {
        let (key, path) = file
            .split_once('=')
            .context("File association must be KEY=PATH")?;
        ensure!(
            !key.is_empty() && !path.is_empty(),
            "File association must name a key and path"
        );
        ensure!(
            associations
                .insert(key.to_owned(), absolute(&invocation, Path::new(path)))
                .is_none(),
            "Duplicate file association"
        );
    }
    let engine = engine(session.config().app_config(), &invocation)?;
    let result = async {
        let resumed = cancellable(
            session,
            engine.resume_saved_instance(root, associations, None),
        )
        .await?
        .context("No pending instance operation")?;
        ensure!(
            expected == resumed.saved.identity(),
            "Selected pending instance changed; inspect its new identity"
        );
        let Some(prepared) = require_instance_ready(
            session,
            &engine,
            resumed.preparation,
            ApplicationMode::Apply,
            true,
        )
        .await?
        else {
            return Ok(());
        };
        let mut published = false;
        apply(
            session,
            &engine,
            prepared,
            "Instance continuation",
            |receipt| {
                let ExecutionReceipt::Instance(receipt) = receipt else {
                    anyhow::bail!("Unexpected instance receipt")
                };
                published = true;
                Ok(text::completed(&receipt.record, &receipt.release_version))
            },
        )
        .await?;
        if published {
            // Cleanup follows publication; a cleanup failure cannot undo completed installation.
            match engine.discard_saved_instance(resumed.saved).await {
                Ok(true) => {}
                Ok(false) => session
                    .display()
                    .status()
                    .warning("Instance applied; pending state changed and was retained"),
                Err(error) => session.display().status().warning(&format!(
                    "Instance applied; pending cleanup failed: {error:#}"
                )),
            }
        }
        Ok(())
    }
    .await;
    engine.shutdown().await;
    result
}

fn environment(
    side: Option<&str>,
    layout: Option<InstanceLayout>,
    installed: Option<&crate::engine::instance::InstanceRecord>,
) -> Result<(InstanceSide, InstanceLayout)> {
    let side = side
        .map(|value| match value {
            "client" => Ok(InstanceSide::Client),
            "server" => Ok(InstanceSide::Server),
            _ => anyhow::bail!("Instance side must be client or server"),
        })
        .transpose()?;
    if let Some(record) = installed {
        ensure!(
            side.is_none_or(|side| side == record.side),
            "Explicit side conflicts with the installed environment"
        );
        ensure!(
            layout.is_none_or(|layout| layout == record.layout),
            "Explicit layout conflicts with the installed layout"
        );
        Ok((record.side, record.layout))
    } else {
        Ok((
            side.unwrap_or(InstanceSide::Client),
            layout.unwrap_or_default(),
        ))
    }
}
async fn inspect_optional(
    session: &dyn Session,
    root: PathBuf,
    state: PathBuf,
) -> Result<
    crate::engine::runtime::RetainedOutput<
        Option<(crate::engine::instance::InstanceRecord, DecodedRelease)>,
    >,
> {
    initialize::discover(session, move |mut scope| async move {
        let mut resources = operation_resources().capture;
        resources.scratch_bytes = 0;
        let work =
            scope.spawn_blocking(resources, operation_resources().prepared, move |cancel| {
                crate::engine::instance::inspect_optional(
                    &root,
                    None,
                    crate::engine::publication::RecoveryReader::new(state),
                    SnapshotLimits::default(),
                    &cancel,
                )
            })?;
        scope.accept(work.wait().await?)?.transpose()
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_runtime_exit_uses_empack_classification() {
        for code in [0, 7, 130] {
            // A real child supplies the same status value used by the launch receipt.
            // This tests CLI classification, not Java or generated-script acceptance.
            #[cfg(windows)]
            let status = std::process::Command::new("cmd")
                .args(["/d", "/c", &format!("exit /b {code}")])
                .status()
                .unwrap();
            #[cfg(not(windows))]
            let status = std::process::Command::new("/bin/sh")
                .args(["-c", &format!("exit {code}")])
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(code));
            match require_runtime_success(status) {
                Ok(()) => assert_eq!(code, 0),
                Err(error) => {
                    assert_eq!(
                        crate::application::classify_error(&error),
                        if code == 130 {
                            crate::application::EmpackExitCode::Interrupted
                        } else {
                            crate::application::EmpackExitCode::General
                        }
                    );
                    assert!(format!("{error:#}").contains(&status.to_string()));
                }
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn signalled_runtime_retains_signal_and_interrupt_classification() {
        use std::os::unix::process::ExitStatusExt;
        for signal in [libc::SIGINT, libc::SIGTERM] {
            let status = std::process::Command::new("/bin/sh")
                .args(["-c", &format!("kill -{signal} $$")])
                .status()
                .unwrap();
            assert_eq!(status.signal(), Some(signal));
            let error = require_runtime_success(status).unwrap_err();
            let retained = error
                .downcast_ref::<crate::application::process_runtime::RuntimeExit>()
                .unwrap();
            assert_eq!(retained.0, status);
            assert_eq!(
                crate::application::classify_error(&error),
                if signal == libc::SIGINT {
                    crate::application::EmpackExitCode::Interrupted
                } else {
                    crate::application::EmpackExitCode::General
                }
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_runtime_control_status_is_not_an_arbitrary_failure() {
        use std::os::windows::process::ExitStatusExt;
        for (raw, expected) in [
            (0xC000_013A, crate::application::EmpackExitCode::Interrupted),
            (0xC000_0005, crate::application::EmpackExitCode::General),
        ] {
            let error =
                require_runtime_success(std::process::ExitStatus::from_raw(raw)).unwrap_err();
            assert_eq!(crate::application::classify_error(&error), expected);
        }
    }
}
