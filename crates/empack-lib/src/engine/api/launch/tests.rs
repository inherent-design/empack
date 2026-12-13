use super::*;
use crate::engine::{
    content::{InitialObservation, SourceEvidencePolicy, verify_stream},
    instance::{InstanceAction, InstanceSide},
    release::*,
};
use std::{fs, path::Path, time::Duration};

#[test]
fn runtime_fixture() {
    let current = std::env::current_dir().unwrap();
    if current
        .join("inject-terminal-restoration-failure")
        .is_file()
    {
        fs::write(current.join("retired-pid"), std::process::id().to_string()).unwrap();
        return;
    }

    if !current.join("launch-fixture").is_file() {
        return;
    }
    if current.join("descendant-fixture").is_file() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child.args([
            "--exact",
            "engine::api::launch::tests::runtime_descendant",
            "--nocapture",
        ]);
        let descendant = child.spawn().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        while !current.join("descendant-started").exists() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        // The fixture deliberately exits without waiting, like a daemonizing game helper.
        drop(descendant);
        return;
    }
    let observed = serde_json::json!({
        "cwd": current,
        "program": std::env::current_exe().unwrap(),
        "arguments": std::env::args().skip(1).collect::<Vec<_>>(),
        "pid": std::process::id(),
    });
    fs::write(
        current.join("launch-observed.tmp"),
        serde_json::to_vec(&observed).unwrap(),
    )
    .unwrap();
    fs::rename(
        current.join("launch-observed.tmp"),
        current.join("launch-observed.json"),
    )
    .unwrap();
    fs::write(current.join("launch-started"), b"running").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while !current.join("launch-exit").exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "fixture retirement timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn install_request(bytes: &[u8]) -> InstallInstanceRequest {
    let file = ReleaseFile {
        world_root: None,
        key: "mod".into(),
        destination: "mods/a.jar".into(),
        layer: ReleaseLayer::Common,
        policy: FilePolicy::Managed,
        client: Participation::Required,
        server: Participation::Required,
        sha256: hash(bytes),
        bytes: bytes.len() as u64,
        readonly: false,
        executable: false,
        assertions: vec![],
        asset: None,
        source: ReleaseSource::Asset {
            path: "assets/a".into(),
        },
    };
    let content = verify_stream(
        &mut &*bytes,
        &file.expected().unwrap(),
        file.bytes,
        SourceEvidencePolicy::Compatibility,
        InitialObservation::RequireEvidence,
        &crate::application::process_runtime::Cancellation::default(),
    )
    .unwrap();
    let payload = DecodedRelease::encode(ReleaseDocument {
        require_subscription: false,
        server_launch: None,
        schema: crate::engine::release::RELEASE_SCHEMA,
        pack: "launch".into(),
        version: "1".into(),
        minimum_engine: ">=0.8.0-beta".into(),
        runtime: ReleaseRuntime {
            minecraft: "1.21.1".into(),
            loader: ReleaseLoader::Vanilla,
            java: crate::engine::release::ReleaseJava::for_game("1.21.1", 21).unwrap(),
        },
        choices: vec![],
        files: vec![file],
    })
    .unwrap();
    InstallInstanceRequest {
        require_subscription: false,
        conflicts: Vec::new(),
        action: InstanceAction::Apply,
        release: SelectedRelease::Snapshot(
            trust::SelectedSnapshot::select(
                payload.bytes(),
                payload.id(),
                &semver::Version::parse("0.8.0-beta").unwrap(),
            )
            .unwrap(),
        ),
        side: InstanceSide::Client,
        layout: None,
        choices: vec![],
        supplied: BTreeMap::from([("mod".into(), content)]),
        local_files: BTreeMap::new(),
        assets: None,
    }
}
fn grant(prepared: &PreparedOperation, runtime: bool) -> ExecutionGrant {
    ExecutionGrant {
        plan: prepared.view().plan(),
        replacement: prepared.view().replacement(),
        network: NetworkPermission::Offline,
        run_installer: false,
        run_runtime: runtime,
    }
}
fn request() -> LaunchInstanceRequest {
    LaunchInstanceRequest {
        java_runtime: false,
        server: false,
        expected_release: None,
        program: std::env::current_exe().unwrap(),
        arguments: vec![
            "--exact".into(),
            "engine::api::launch::tests::runtime_fixture".into(),
            "--nocapture".into(),
        ],
    }
}
async fn prepare(engine: &Engine, root: &Path, input: impl Into<Request>) -> PreparedOperation {
    let Preparation::Ready(prepared) = engine.prepare(root.to_owned(), input).await.unwrap() else {
        panic!()
    };
    prepared
}
async fn install(engine: &Engine, root: &Path) {
    let prepared = prepare(engine, root, install_request(b"original")).await;
    let grant = grant(&prepared, false);
    let mut operation = engine.start(prepared.authorize(grant).unwrap()).unwrap();
    assert!(matches!(
        &*operation.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::Completed(_))
    ));
    engine.release_completed(operation.id());
}
#[tokio::test]
async fn runtime_lease_blocks_updates_and_duplicate_launch_until_owned_retirement() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (engine, governor) = super::super::tests::engine(state.path().join("state"));
    install(&engine, root.path()).await;
    fs::write(root.path().join("game/launch-fixture"), b"wait").unwrap();
    let preview = prepare(&engine, root.path(), request()).await;
    let denied = grant(&preview, false);
    assert!(preview.authorize(denied).is_err());
    assert!(!root.path().join("game/launch-started").exists());
    let prepared = prepare(&engine, root.path(), request()).await;
    let granted = grant(&prepared, true);
    let mut running = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    tokio::time::timeout(Duration::from_secs(15), async {
        while !root.path().join("game/launch-started").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    // The lifetime lease protects this instance, not every instance using the
    // host store. Another root can prepare and retire while this child runs.
    let other = tempfile::tempdir().unwrap();
    install(&engine, other.path()).await;
    fs::write(other.path().join("game/launch-fixture"), b"wait").unwrap();
    fs::write(other.path().join("game/launch-exit"), b"exit").unwrap();
    let independent = prepare(&engine, other.path(), request()).await;
    let granted = grant(&independent, true);
    let mut independent = engine
        .start(independent.authorize(granted).unwrap())
        .unwrap();
    let result = tokio::time::timeout(Duration::from_secs(15), independent.wait())
        .await
        .unwrap();
    assert!(
        matches!(&*result, OperationOutcome::Completed(ExecutionOutcome::Completed(
        ExecutionReceipt::Launch(receipt))) if receipt.status.success()),
        "a second root must launch while the first runtime remains active"
    );
    assert!(other.path().join("game/launch-started").exists());
    assert!(!root.path().join("game/launch-exit").exists());
    drop(result);
    engine.release_completed(independent.id());
    drop(independent);
    let recover = prepare(&engine, root.path(), AcknowledgeStoppedRuntime).await;
    let granted = grant(&recover, false);
    let mut recover = engine.start(recover.authorize(granted).unwrap()).unwrap();
    assert!(matches!(
        &*recover.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
    ));
    engine.release_completed(recover.id());
    let duplicate = prepare(&engine, root.path(), request()).await;
    let granted = grant(&duplicate, true);
    let mut duplicate = engine.start(duplicate.authorize(granted).unwrap()).unwrap();
    assert!(matches!(
        &*duplicate.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
    ));
    engine.release_completed(duplicate.id());
    let changed = prepare(&engine, root.path(), install_request(b"next")).await;
    let granted = grant(&changed, false);
    let mut changed = engine.start(changed.authorize(granted).unwrap()).unwrap();
    assert!(matches!(
        &*changed.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
    ));
    engine.release_completed(changed.id());
    assert_eq!(
        fs::read(root.path().join("game/mods/a.jar")).unwrap(),
        b"original"
    );
    running.cancel();
    tokio::time::timeout(Duration::from_secs(15), running.wait())
        .await
        .unwrap();
    engine.release_completed(running.id());
    assert!(
        engine
            .prepare(root.path().to_owned(), AcknowledgeStoppedRuntime)
            .await
            .is_err(),
        "confirmed cancellation clears runtime evidence"
    );
    // A fully retired process releases both locks; a later launch can finish normally.
    fs::write(root.path().join("game/launch-exit"), b"exit").unwrap();
    let prepared = prepare(&engine, root.path(), request()).await;
    let granted = grant(&prepared, true);
    let mut completed = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    let outcome = completed.wait().await;
    let OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Launch(receipt))) =
        &*outcome
    else {
        panic!("runtime failed")
    };
    assert!(receipt.status.success());
    drop(outcome);
    engine.release_completed(completed.id());
    drop(completed);
    drop(running);
    drop(duplicate);
    drop(changed);
    engine.shutdown().await;
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}
#[tokio::test]
async fn launch_rejects_missing_modified_and_late_changed_installed_content() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (engine, _) = super::super::tests::engine(state.path().join("state"));
    assert!(
        engine
            .prepare(root.path().to_owned(), request())
            .await
            .is_err()
    );
    install(&engine, root.path()).await;
    let prepared = prepare(&engine, root.path(), request()).await;
    let granted = grant(&prepared, true);
    fs::write(root.path().join("game/mods/a.jar"), b"edited").unwrap();
    assert!(
        engine
            .prepare(root.path().to_owned(), request())
            .await
            .is_err()
    );
    let mut operation = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    assert!(matches!(
        &*operation.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
    ));
    engine.release_completed(operation.id());
    fs::remove_file(root.path().join("game/mods/a.jar")).unwrap();
    assert!(
        engine
            .prepare(root.path().to_owned(), request())
            .await
            .is_err()
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn launcher_rewritten_seed_icon_survives_preparation_and_launch() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (engine, _) = super::super::tests::engine(state.path().join("state"));
    let mut input = install_request(b"publisher icon");
    let mut document = input.release.release().document().clone();
    document.files[0].destination = "icon.png".into();
    document.files[0].policy = FilePolicy::Seed;
    let release = DecodedRelease::encode(document).unwrap();
    input.release = SelectedRelease::Snapshot(
        trust::SelectedSnapshot::select(
            release.bytes(),
            release.id(),
            &semver::Version::parse("0.8.0-beta").unwrap(),
        )
        .unwrap(),
    );
    // Prism writes its icon before the first preparation hook as well as later
    // launches. Seed installation must retain that preexisting launcher content.
    fs::create_dir_all(root.path().join("game")).unwrap();
    fs::write(root.path().join("game/icon.png"), b"Prism icon").unwrap();
    let prepared = prepare(&engine, root.path(), input).await;
    let granted = grant(&prepared, false);
    let mut installed = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    assert!(matches!(
        &*installed.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::Completed(_))
    ));
    engine.release_completed(installed.id());
    assert_eq!(
        fs::read(root.path().join("game/icon.png")).unwrap(),
        b"Prism icon"
    );
    fs::write(root.path().join("game/icon.png"), b"next Prism icon").unwrap();
    let prepared = prepare(&engine, root.path(), request()).await;
    let granted = grant(&prepared, true);
    let mut launched = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    assert!(matches!(
        &*launched.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Launch(receipt)))
            if receipt.status.success()
    ));
    engine.release_completed(launched.id());
    assert_eq!(
        fs::read(root.path().join("game/icon.png")).unwrap(),
        b"next Prism icon"
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn empty_native_installation_has_a_launchable_owned_directory() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (engine, _) = super::super::tests::engine(state.path().join("state"));
    let mut input = install_request(b"unused");
    let mut document = input.release.release().document().clone();
    document.files.clear();
    let release = DecodedRelease::encode(document).unwrap();
    input.release = SelectedRelease::Snapshot(
        trust::SelectedSnapshot::select(
            release.bytes(),
            release.id(),
            &semver::Version::parse("0.8.0-beta").unwrap(),
        )
        .unwrap(),
    );
    input.supplied.clear();
    let prepared = prepare(&engine, root.path(), input).await;
    let granted = grant(&prepared, false);
    let mut installed = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    assert!(matches!(
        &*installed.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::Completed(_))
    ));
    engine.release_completed(installed.id());
    assert!(root.path().join("game/.empack-layout").is_file());
    let prepared = prepare(&engine, root.path(), request()).await;
    let granted = grant(&prepared, true);
    let mut operation = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    let result = operation.wait().await;
    assert!(
        matches!(&*result, OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Launch(receipt))) if receipt.status.success())
    );
    drop(result);
    engine.release_completed(operation.id());
    engine.shutdown().await;
}

#[tokio::test]
async fn failed_spawn_does_not_leave_runtime_recovery_evidence() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (engine, _) = super::super::tests::engine(state.path().join("state"));
    install(&engine, root.path()).await;
    let mut input = request();
    input.program = root.path().join("missing-executable");
    let prepared = prepare(&engine, root.path(), input).await;
    let granted = grant(&prepared, true);
    let mut operation = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    assert!(matches!(
        &*operation.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
    ));
    engine.release_completed(operation.id());
    assert!(
        engine
            .prepare(root.path().to_owned(), AcknowledgeStoppedRuntime)
            .await
            .is_err()
    );
    engine.shutdown().await;
}

#[test]
fn runtime_descendant() {
    let root = std::env::current_dir().unwrap();
    if !root.join("descendant-fixture").is_file() {
        return;
    }
    // Publish readiness only after the observable work fixture exists.
    fs::write(root.join("descendant-heartbeat"), b"initial").unwrap();
    fs::write(root.join("descendant-started"), b"started").unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < end {
        fs::write(
            root.join("descendant-heartbeat"),
            format!("{:?}", std::time::Instant::now()),
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[tokio::test]
async fn launcher_exit_does_not_authorize_publication_until_descendants_retire() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (engine, _) = super::super::tests::engine(state.path().join("state"));
    install(&engine, root.path()).await;
    fs::write(root.path().join("game/launch-fixture"), b"fixture").unwrap();
    fs::write(root.path().join("game/descendant-fixture"), b"fixture").unwrap();
    let prepared = prepare(&engine, root.path(), request()).await;
    let granted = grant(&prepared, true);
    let mut operation = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    let result = tokio::time::timeout(Duration::from_secs(15), operation.wait())
        .await
        .unwrap();
    assert!(root.path().join("game/descendant-started").exists());
    let heartbeat = fs::read(root.path().join("game/descendant-heartbeat")).unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        fs::read(root.path().join("game/descendant-heartbeat")).unwrap(),
        heartbeat
    );
    match &*result {
        OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Launch(
            receipt,
        ))) => {
            assert!(receipt.status.success());
            assert!(
                engine
                    .prepare(root.path().to_owned(), AcknowledgeStoppedRuntime)
                    .await
                    .is_err()
            );
        }
        // Some hosts retain reparented zombies. Unconfirmed retirement must remain blocked.
        OperationOutcome::Completed(ExecutionOutcome::ExecutionUncertain(error)) => {
            assert!(error.is::<RuntimeRecoveryRequired>());
            let pending = prepare(&engine, root.path(), AcknowledgeStoppedRuntime).await;
            drop(pending);
            let mutation = prepare(&engine, root.path(), install_request(b"new")).await;
            let granted = grant(&mutation, false);
            let mut blocked = engine.start(mutation.authorize(granted).unwrap()).unwrap();
            assert!(matches!(
                &*blocked.wait().await,
                OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
            ));
            engine.release_completed(blocked.id());
            assert_eq!(
                fs::read(root.path().join("game/mods/a.jar")).unwrap(),
                b"original"
            );
        }
        _ => panic!("unexpected runtime outcome"),
    }
    drop(result);
    engine.release_completed(operation.id());
    engine.shutdown().await;
}

#[test]
fn runtime_recovery_failure_takes_precedence_over_cancellation() {
    let error = anyhow::Error::new(crate::application::process_runtime::Interrupted)
        .context(RuntimeRecoveryRequired);
    assert!(matches!(
        ExecutionOutcome::failed(error, true),
        ExecutionOutcome::ExecutionUncertain(_)
    ));
}

#[tokio::test]
async fn cancellation_cannot_discard_failed_runtime_evidence_cleanup() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let state_path = state.path().join("state");
    let (engine, _) = super::super::tests::engine(state_path.clone());
    install(&engine, root.path()).await;
    fs::write(root.path().join("game/launch-fixture"), b"fixture").unwrap();
    let prepared = prepare(&engine, root.path(), request()).await;
    let granted = grant(&prepared, true);
    let mut running = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    tokio::time::timeout(Duration::from_secs(15), async {
        while !root.path().join("game/launch-started").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let native_root = crate::engine::snapshot::ProjectReadRoot::open(root.path()).unwrap();
    let key = crate::engine::publication::root_key(&native_root).unwrap();
    let marker = state_path.join(key).join("runtime.json");
    assert!(marker.is_file());
    fs::write(&marker, b"changed recovery evidence").unwrap();
    running.cancel();
    let outcome = tokio::time::timeout(Duration::from_secs(15), running.wait())
        .await
        .unwrap();
    assert!(
        matches!(&*outcome, OperationOutcome::Completed(ExecutionOutcome::ExecutionUncertain(error)) if error.is::<RuntimeRecoveryRequired>())
    );
    assert_eq!(fs::read(marker).unwrap(), b"changed recovery evidence");
    drop(outcome);
    engine.release_completed(running.id());
    engine.shutdown().await;
}

#[tokio::test]
async fn launch_binds_the_release_selected_by_prelaunch() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (engine, _) = super::super::tests::engine(state.path().join("state"));
    install(&engine, root.path()).await;
    let mut input = request();
    input.expected_release = Some("00".repeat(32));
    assert!(engine.prepare(root.path().to_owned(), input).await.is_err());
    assert!(!root.path().join("game/launch-started").exists());
    engine.shutdown().await;
}

#[tokio::test]
async fn server_launch_uses_completed_entry_point_and_refuses_runtime_drift() {
    for mitigation in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let (engine, _) = super::super::tests::engine(state.path().join("state"));
        let mut input = install_request(b"server bytes");
        let mut document = input.release.release().document().clone();
        document.files[0].destination = "server-exact.jar".into();
        if mitigation {
            document.runtime.loader = crate::engine::release::ReleaseLoader::Fabric {
                version: "0.16.0".into(),
            };
            document.minimum_engine = ">=0.8.8-beta".into();
        }
        document.server_launch = Some(ReleaseServerLaunch::Jar {
            path: "server-exact.jar".into(),
            jvm_options: if mitigation {
                vec![crate::engine::release::ServerJvmOption::DisableBase64Intrinsics]
            } else {
                Vec::new()
            },
        });
        let release = DecodedRelease::encode(document).unwrap();
        input.release = SelectedRelease::Snapshot(
            trust::SelectedSnapshot::select(
                release.bytes(),
                release.id(),
                &semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
            )
            .unwrap(),
        );
        input.side = InstanceSide::Server;
        let prepared = prepare(&engine, root.path(), input).await;
        let approval = grant(&prepared, false);
        let mut operation = engine.start(prepared.authorize(approval).unwrap()).unwrap();
        assert!(matches!(
            &*operation.wait().await,
            OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Instance(_)))
        ));
        engine.release_completed(operation.id());
        let selected_program = std::env::current_exe().unwrap();
        let selected = || LaunchInstanceRequest {
            java_runtime: false,
            server: true,
            expected_release: Some(release.id().into()),
            program: selected_program.clone(),
            arguments: vec!["nogui".into(), "literal argument".into()],
        };
        let prepared = prepare(&engine, root.path(), selected()).await;
        let PreparedKind::Launch(launch) = &**prepared.data else {
            panic!()
        };
        assert_eq!(launch.command.get_program(), selected_program.as_os_str());
        assert_eq!(
            launch
                .command
                .get_current_dir()
                .unwrap()
                .canonicalize()
                .unwrap(),
            root.path().join("game").canonicalize().unwrap()
        );
        let expected = if mitigation {
            vec![
                "-XX:+UnlockDiagnosticVMOptions",
                "-XX:-UseBASE64Intrinsics",
                "-jar",
                "server-exact.jar",
                "nogui",
                "literal argument",
            ]
        } else {
            vec!["-jar", "server-exact.jar", "nogui", "literal argument"]
        };
        assert_eq!(launch.command.get_args().collect::<Vec<_>>(), expected);
        drop(prepared);
        fs::write(root.path().join("game/server-exact.jar"), b"changed").unwrap();
        assert!(
            engine
                .prepare(root.path().to_owned(), selected())
                .await
                .is_err()
        );
        engine.shutdown().await;
    }
}

#[cfg(unix)]
#[tokio::test]
async fn java_validation_requires_approval_and_retires_before_rejecting_old_java() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (engine, _) = super::super::tests::engine(state.path().join("state"));
    let mut input = install_request(b"server bytes");
    let mut document = input.release.release().document().clone();
    document.server_launch = Some(ReleaseServerLaunch::Jar {
        path: "mods/a.jar".into(),
        jvm_options: Vec::new(),
    });
    let release = DecodedRelease::encode(document).unwrap();
    input.release = SelectedRelease::Snapshot(
        trust::SelectedSnapshot::select(
            release.bytes(),
            release.id(),
            &semver::Version::parse("0.8.0-beta").unwrap(),
        )
        .unwrap(),
    );
    input.side = InstanceSide::Server;
    let prepared = prepare(&engine, root.path(), input).await;
    let approval = grant(&prepared, false);
    let mut operation = engine.start(prepared.authorize(approval).unwrap()).unwrap();
    assert!(matches!(
        &*operation.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Instance(_)))
    ));
    let program = state.path().join("selected-java");
    for (server, version) in [
        (true, "1.8"),
        (true, "25"),
        (true, "21"),
        (false, "25"),
        (false, "21"),
    ] {
        let started = root.path().join("game/server-started");
        if started.exists() {
            fs::remove_file(&started).unwrap();
        }
        fs::write(&program, format!("#!/bin/sh\nif [ \"$1\" = '-XshowSettings:properties' ]; then\n  echo probe > java-probed\n  echo 'java.specification.version = {version}' >&2\n  exit 0\nfi\nprintf '%s\\n' \"$@\" > server-started\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        let selected = || LaunchInstanceRequest {
            java_runtime: !server,
            server,
            expected_release: None,
            program: program.clone(),
            arguments: vec!["nogui".into()],
        };
        let preview = prepare(&engine, root.path(), selected()).await;
        assert!(!root.path().join("game/java-probed").exists());
        let denied = grant(&preview, false);
        assert!(preview.authorize(denied).is_err());
        let prepared = prepare(&engine, root.path(), selected()).await;
        let approved = grant(&prepared, true);
        let mut operation = engine.start(prepared.authorize(approved).unwrap()).unwrap();
        let result = operation.wait().await;
        if version != "21" {
            let OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(error)) =
                &*result
            else {
                panic!()
            };
            if version == "1.8" {
                assert!(error.to_string().contains("requires Java 21"));
            } else {
                assert!(error.to_string().contains("release admits [21]"));
            }
            assert!(!root.path().join("game/server-started").exists());
        } else {
            assert!(matches!(
                &*result,
                OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Launch(
                    _
                )))
            ));
            assert_eq!(
                fs::read_to_string(root.path().join("game/server-started")).unwrap(),
                if server {
                    "-jar\nmods/a.jar\nnogui\n"
                } else {
                    "nogui\n"
                }
            );
        }
        fs::remove_file(root.path().join("game/java-probed")).unwrap();
        engine.release_completed(operation.id());
        // Both successful and incompatible probes retire normally; neither strands runtime evidence.
        assert!(
            engine
                .prepare(root.path().to_owned(), selected())
                .await
                .is_ok()
        );
    }
    engine.shutdown().await;
}

#[tokio::test]
async fn terminal_cleanup_failure_clears_confirmed_runtime_ownership() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (engine, _) = super::super::tests::engine(state.path().join("state"));
    install(&engine, root.path()).await;
    let fault = root.path().join("game/inject-terminal-restoration-failure");
    fs::write(&fault, b"fail after retirement").unwrap();
    let prepared = prepare(&engine, root.path(), request()).await;
    let granted = grant(&prepared, true);
    let mut operation = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    let outcome = operation.wait().await;
    let OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(error)) = &*outcome
    else {
        panic!("terminal cleanup was not classified as a retired failure")
    };
    assert!(format!("{error:#}").contains("terminal cleanup failed"));
    assert!(!error.is::<RuntimeRecoveryRequired>());
    #[cfg(unix)]
    {
        let pid: i32 = fs::read_to_string(root.path().join("game/retired-pid"))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(unsafe { libc::kill(-pid, 0) }, -1);
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH)
        );
    }
    drop(outcome);
    engine.release_completed(operation.id());
    assert!(
        engine
            .prepare(root.path().to_owned(), AcknowledgeStoppedRuntime)
            .await
            .is_err()
    );
    fs::remove_file(fault).unwrap();
    install(&engine, root.path()).await;
    let prepared = prepare(&engine, root.path(), request()).await;
    let granted = grant(&prepared, true);
    let mut next = engine.start(prepared.authorize(granted).unwrap()).unwrap();
    assert!(matches!(&*next.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Launch(receipt))) if receipt.status.success()));
    engine.release_completed(next.id());
    engine.shutdown().await;
}
