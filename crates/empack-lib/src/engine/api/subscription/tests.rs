use super::*;
use crate::engine::release::trust::{ChannelDocument, ChannelRelease, EnvelopeKind, sign};
use ed25519_dalek::SigningKey;
use std::{fs, path::Path};
fn enroll(key: &SigningKey) -> SubscriptionRequest {
    SubscriptionRequest::Enroll {
        pack: "fixture".into(),
        channel: "stable".into(),
        url: "https://publisher.test/stable.json".into(),
        keys: vec![key.verifying_key()],
    }
}
fn observe(key: &SigningKey, sequence: u64, release: &str) -> SubscriptionRequest {
    observe_bounded(key, sequence, release, 1024)
}
fn observe_bounded(
    key: &SigningKey,
    sequence: u64,
    release: &str,
    maximum_bytes: u64,
) -> SubscriptionRequest {
    let document = ChannelDocument {
        schema: 2,
        pack: "fixture".into(),
        channel: "stable".into(),
        sequence,
        minimum_engine: ">=0.8.0-beta".into(),
        release: ChannelRelease {
            id: release.into(),
            url: "https://publisher.test/release.json".into(),
            maximum_bytes,
        },
    };
    SubscriptionRequest::Observe {
        envelope: sign(EnvelopeKind::Channel, &document.encode().unwrap(), &[key]).unwrap(),
        engine: semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
    }
}
async fn apply(engine: &Engine, root: &Path, request: SubscriptionRequest) -> SubscriptionRecord {
    let Preparation::Ready(prepared) = engine.prepare(root.to_owned(), request).await.unwrap()
    else {
        panic!()
    };
    let grant = ExecutionGrant {
        plan: prepared.view().plan(),
        network: NetworkPermission::Offline,
        run_installer: false,
        run_runtime: false,
        replacement: prepared.view().replacement(),
    };
    let mut operation = engine.start(prepared.authorize(grant).unwrap()).unwrap();
    let result = operation.wait().await;
    let OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Subscription(
        receipt,
    ))) = &*result
    else {
        panic!("subscription did not publish")
    };
    let record = receipt.record.clone();
    drop(result);
    engine.release_completed(operation.id());
    record
}
#[tokio::test]
async fn enrollment_rotation_revocation_and_restart_retain_sequence_authority() {
    let root = tempfile::tempdir().unwrap();
    let host = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[11; 32]);
    let next = SigningKey::from_bytes(&[12; 32]);
    let (engine, governor) = super::super::tests::engine(host.path().join("state"));
    let Preparation::Ready(preview) = engine
        .prepare(root.path().to_owned(), enroll(&key))
        .await
        .unwrap()
    else {
        panic!()
    };
    drop(preview);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    let enrolled = apply(&engine, root.path(), enroll(&key)).await;
    let public: String = key
        .verifying_key()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(enrolled.pack, "fixture");
    assert_eq!(enrolled.channel, "stable");
    assert_eq!(enrolled.url, "https://publisher.test/stable.json");
    assert_eq!(enrolled.keys, [public]);
    assert!(
        engine
            .prepare(root.path().to_owned(), enroll(&next))
            .await
            .is_err()
    );
    let before_observation = fs::read(root.path().join(".empack/subscription.json")).unwrap();
    let Preparation::Ready(first_offer) = engine
        .prepare(root.path().to_owned(), observe(&key, 7, &"a".repeat(64)))
        .await
        .unwrap()
    else {
        panic!()
    };
    let OperationPreview::Subscription(first_view) = first_offer.view() else {
        panic!()
    };
    assert_eq!(first_view.previous_floor, None);
    assert_eq!(first_view.record.floor.as_ref().unwrap().sequence, 7);
    drop(first_offer);
    assert_eq!(
        fs::read(root.path().join(".empack/subscription.json")).unwrap(),
        before_observation
    );
    apply(&engine, root.path(), observe(&key, 7, &"a".repeat(64))).await;
    engine.shutdown().await;
    assert_eq!(governor.status().reserved, ResourceRequest::default());
    let (engine, governor) = super::super::tests::engine(host.path().join("state"));
    let persisted = fs::read(root.path().join(".empack/subscription.json")).unwrap();
    let Preparation::Ready(reopened) = engine
        .prepare(
            root.path().to_owned(),
            SubscriptionRequest::ReplaceKeys {
                keys: vec![key.verifying_key()],
            },
        )
        .await
        .unwrap()
    else {
        panic!()
    };
    let OperationPreview::Subscription(view) = reopened.view() else {
        panic!()
    };
    assert_eq!(view.previous_floor.as_ref().unwrap().sequence, 7);
    assert_eq!(view.record.pack, "fixture");
    assert_eq!(view.record.channel, "stable");
    assert_eq!(view.record.url, "https://publisher.test/stable.json");
    drop(reopened);
    assert_eq!(
        fs::read(root.path().join(".empack/subscription.json")).unwrap(),
        persisted
    );
    assert!(
        engine
            .prepare(root.path().to_owned(), observe(&key, 6, &"a".repeat(64)))
            .await
            .is_err()
    );
    assert!(
        engine
            .prepare(root.path().to_owned(), observe(&key, 7, &"b".repeat(64)))
            .await
            .is_err()
    );
    for sequence in [7, 8] {
        let before = fs::read(root.path().join(".empack/subscription.json")).unwrap();
        let Preparation::Ready(preview) = engine
            .prepare(
                root.path().to_owned(),
                observe(&key, sequence, &"a".repeat(64)),
            )
            .await
            .unwrap()
        else {
            panic!()
        };
        let OperationPreview::Subscription(view) = preview.view() else {
            panic!()
        };
        assert_eq!(view.previous_floor.as_ref().unwrap().sequence, 7);
        assert_eq!(view.record.floor.as_ref().unwrap().sequence, sequence);
        assert_eq!(view.previous_floor == view.record.floor, sequence == 7);
        drop(preview);
        assert_eq!(
            fs::read(root.path().join(".empack/subscription.json")).unwrap(),
            before
        );
    }
    apply(&engine, root.path(), observe(&key, 7, &"a".repeat(64))).await;
    let rotated = apply(
        &engine,
        root.path(),
        SubscriptionRequest::ReplaceKeys {
            keys: vec![next.verifying_key()],
        },
    )
    .await;
    assert!(
        rotated
            .authenticated_channel(
                &semver::Version::parse(crate::engine::compatibility_version()).unwrap()
            )
            .is_err(),
        "Retained metadata must be reverified after key replacement"
    );
    assert_eq!(rotated.floor.unwrap().sequence, 7);
    assert!(
        engine
            .prepare(root.path().to_owned(), observe(&key, 8, &"b".repeat(64)))
            .await
            .is_err()
    );
    apply(&engine, root.path(), observe(&next, 8, &"b".repeat(64))).await;
    let disabled = apply(
        &engine,
        root.path(),
        SubscriptionRequest::ReplaceKeys { keys: vec![] },
    )
    .await;
    assert!(
        disabled
            .authenticated_channel(
                &semver::Version::parse(crate::engine::compatibility_version()).unwrap()
            )
            .is_err()
    );
    assert_eq!(disabled.floor.unwrap().sequence, 8);
    assert!(
        engine
            .prepare(root.path().to_owned(), observe(&next, 9, &"b".repeat(64)))
            .await
            .is_err()
    );
    assert!(!root.path().join("game").exists());
    assert!(!root.path().join(".empack/instance.json").exists());
    engine.shutdown().await;
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}
#[tokio::test]
async fn subscription_rejects_copied_roots_and_late_trust_edits() {
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let host = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[11; 32]);
    let (engine, _) = super::super::tests::engine(host.path().join("state"));
    apply(&engine, root.path(), enroll(&key)).await;
    let path = root.path().join(".empack/subscription.json");
    fs::create_dir_all(other.path().join(".empack")).unwrap();
    fs::copy(&path, other.path().join(".empack/subscription.json")).unwrap();
    assert!(
        engine
            .prepare(other.path().to_owned(), observe(&key, 1, &"a".repeat(64)))
            .await
            .is_err()
    );
    let Preparation::Ready(prepared) = engine
        .prepare(root.path().to_owned(), observe(&key, 1, &"a".repeat(64)))
        .await
        .unwrap()
    else {
        panic!()
    };
    let grant = ExecutionGrant {
        plan: prepared.view().plan(),
        network: NetworkPermission::Offline,
        run_installer: false,
        run_runtime: false,
        replacement: prepared.view().replacement(),
    };
    fs::write(&path, b"changed locally").unwrap();
    let mut operation = engine.start(prepared.authorize(grant).unwrap()).unwrap();
    assert!(matches!(
        &*operation.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
    ));
    assert_eq!(fs::read(&path).unwrap(), b"changed locally");
    engine.shutdown().await;
}

fn native_release(key: &SigningKey, version: &str) -> (release::DecodedRelease, Vec<u8>) {
    let document = release::DecodedRelease::encode(release::ReleaseDocument {
        require_subscription: false,
        server_launch: None,
        schema: crate::engine::release::RELEASE_SCHEMA,
        pack: "fixture".into(),
        version: version.into(),
        minimum_engine: ">=0.8.0-beta".into(),
        runtime: release::ReleaseRuntime {
            minecraft: "1.21.1".into(),
            loader: release::ReleaseLoader::Vanilla,
            java: crate::engine::release::ReleaseJava::for_game("1.21.1", 21).unwrap(),
        },
        choices: vec![],
        files: vec![],
    })
    .unwrap();
    let envelope = sign(EnvelopeKind::Release, document.bytes(), &[key]).unwrap();
    (document, envelope)
}
fn install(
    selected: impl Into<std::sync::Arc<crate::engine::instance::subscription::SubscribedRelease>>,
) -> InstallInstanceRequest {
    InstallInstanceRequest {
        require_subscription: false,
        conflicts: Vec::new(),
        action: crate::engine::instance::InstanceAction::Apply,
        release: crate::engine::instance::SelectedRelease::Subscribed(selected.into()),
        side: crate::engine::instance::InstanceSide::Client,
        layout: None,
        choices: vec![],
        supplied: BTreeMap::new(),
        local_files: BTreeMap::new(),
        assets: None,
    }
}
#[tokio::test]
async fn subscribed_selection_binds_current_keys_floor_and_exact_signed_release() {
    use crate::engine::{instance::subscription::select_release, publication::RecoveryReader};
    let root = tempfile::tempdir().unwrap();
    let host = tempfile::tempdir().unwrap();
    let state = host.path().join("state");
    let key = SigningKey::from_bytes(&[11; 32]);
    let other = SigningKey::from_bytes(&[12; 32]);
    let (a, signed_a) = native_release(&key, "a");
    let (b, signed_b) = native_release(&key, "b");
    let version = semver::Version::parse(crate::engine::compatibility_version()).unwrap();
    let select = |bytes: &[u8]| {
        select_release(
            root.path(),
            bytes,
            &version,
            RecoveryReader::new(state.clone()),
            &Default::default(),
        )
    };
    let (engine, governor) = super::super::tests::engine(state.clone());
    apply(&engine, root.path(), enroll(&key)).await;
    assert!(
        select(&signed_a).is_err(),
        "a signature alone cannot replace durable channel observation"
    );
    apply(&engine, root.path(), observe(&key, 1, a.id())).await;
    assert!(
        select(&signed_b).is_err(),
        "channel requires its exact selected payload"
    );
    let prior = select(&signed_a).unwrap();
    apply(
        &engine,
        root.path(),
        SubscriptionRequest::ReplaceKeys {
            keys: vec![other.verifying_key()],
        },
    )
    .await;
    assert!(
        engine
            .prepare(root.path().to_owned(), install(prior))
            .await
            .is_err()
    );
    assert!(
        select(&signed_a).is_err(),
        "revoked keys cannot reuse a retained observation"
    );
    apply(
        &engine,
        root.path(),
        SubscriptionRequest::ReplaceKeys {
            keys: vec![key.verifying_key()],
        },
    )
    .await;
    let Preparation::Ready(prepared) = engine
        .prepare(root.path().to_owned(), install(select(&signed_a).unwrap()))
        .await
        .unwrap()
    else {
        panic!()
    };
    let grant = ExecutionGrant {
        plan: prepared.view().plan(),
        network: NetworkPermission::Offline,
        run_installer: false,
        run_runtime: false,
        replacement: prepared.view().replacement(),
    };
    apply(&engine, root.path(), observe(&key, 2, b.id())).await;
    let mut stale = engine.start(prepared.authorize(grant).unwrap()).unwrap();
    assert!(matches!(
        &*stale.wait().await,
        OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
    ));
    engine.release_completed(stale.id());
    drop(stale);
    assert!(!root.path().join(".empack/instance.json").exists());
    let subscription_path = root.path().join(".empack/subscription.json");
    let saved = fs::read(&subscription_path).unwrap();
    let mut mismatched: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    mismatched["floor"]["sequence"] = 1.into();
    fs::write(&subscription_path, serde_json::to_vec(&mismatched).unwrap()).unwrap();
    let before_refusal = fs::read(&subscription_path).unwrap();
    assert!(
        select(&signed_b).is_err(),
        "saved observation is not an incoming offer"
    );
    assert_eq!(fs::read(&subscription_path).unwrap(), before_refusal);
    // Explicit incoming observation is the supported repair, not a reader
    // silently advancing or clearing the retained floor.
    apply(&engine, root.path(), observe(&key, 2, b.id())).await;
    assert_eq!(fs::read(&subscription_path).unwrap(), saved);
    let Preparation::Ready(prepared) = engine
        .prepare(root.path().to_owned(), install(select(&signed_b).unwrap()))
        .await
        .unwrap()
    else {
        panic!()
    };
    let grant = ExecutionGrant {
        plan: prepared.view().plan(),
        network: NetworkPermission::Offline,
        run_installer: false,
        run_runtime: false,
        replacement: prepared.view().replacement(),
    };
    let mut operation = engine.start(prepared.authorize(grant).unwrap()).unwrap();
    let outcome = operation.wait().await;
    let OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Instance(
        receipt,
    ))) = &*outcome
    else {
        panic!("signed installation did not complete")
    };
    assert_eq!(receipt.record.release, b.id());
    drop(outcome);
    engine.release_completed(operation.id());
    drop(operation);
    engine.shutdown().await;
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}

#[tokio::test]
async fn remote_release_uses_durable_channel_and_acquires_exact_relative_assets_after_approval() {
    use crate::engine::{instance::subscription, release::*, runtime::OperationRuntime};
    // Bundling does not replace provenance with an Asset source. Hosted bytes
    // must work for each retained source, including an extracted archive member.
    let sources = [
        ReleaseSource::Asset {
            path: "assets/a%2fb".into(),
        },
        ReleaseSource::Url {
            alternatives: vec!["https://unavailable.test/a".into()],
        },
        ReleaseSource::Provider {
            provider: ReleaseProvider::Modrinth,
            project: "AANobbMI".into(),
            selection: "abcdefgh".into(),
            slot: "primary".into(),
            alternatives: vec![],
        },
        ReleaseSource::Manual {
            instructions: "Download from the author".into(),
            selection: None,
        },
        ReleaseSource::ProviderArchiveMember {
            archive: ReleaseArchiveSource {
                selection: ReleaseSelection {
                    provider: ReleaseProvider::Modrinth,
                    project: "AANobbMI".into(),
                    selection: "abcdefgh".into(),
                    slot: "primary".into(),
                },
                alternatives: vec![],
                assertions: vec![SourceDigest {
                    algorithm: "sha256".into(),
                    value: hash(b"archive"),
                }],
                bytes: Some(100),
                sha256: Some(hash(b"archive")),
            },
            member: "world/level.dat".into(),
        },
    ];
    for (index, (source, bad_asset)) in sources
        .into_iter()
        .flat_map(|s| [(s.clone(), false), (s, true)])
        .enumerate()
    {
        let mut server = mockito::Server::new_async().await;
        let root = tempfile::tempdir().unwrap();
        let host = tempfile::tempdir().unwrap();
        let state = host.path().join("state");
        let key = SigningKey::from_bytes(&[21; 32]);
        let (mut engine, _) = super::super::tests::engine(state.clone());
        let transport = HttpAcquisition::for_loopback_tests()
            .with_test_origin("https://publisher.test", &server.url());
        engine.transport = transport.clone();
        apply(&engine, root.path(), enroll(&key)).await;
        let mut document = native_release(&key, "remote").0.document().clone();
        let world = matches!(&source, ReleaseSource::ProviderArchiveMember { .. });
        let destination = if world {
            "custom/world/level.dat"
        } else {
            "mods/a.jar"
        };
        let installed = root.path().join("game").join(destination);
        document.files.push(ReleaseFile {
            world_root: world.then(|| "custom/world".into()),
            key: "mod".into(),
            destination: destination.into(),
            layer: ReleaseLayer::Common,
            policy: if matches!(&source, ReleaseSource::ProviderArchiveMember { .. }) {
                FilePolicy::Seed
            } else {
                FilePolicy::Managed
            },
            client: Participation::Required,
            server: Participation::Required,
            sha256: hash(b"exact bytes"),
            bytes: 11,
            readonly: false,
            executable: false,
            assertions: vec![SourceDigest {
                algorithm: "sha256".into(),
                value: hash(b"exact bytes"),
            }],
            asset: (!matches!(&source, ReleaseSource::Asset { .. })).then(|| "assets/a%2fb".into()),
            source,
        });
        let release = DecodedRelease::encode(document).unwrap();
        let signed = sign(EnvelopeKind::Release, release.bytes(), &[&key]).unwrap();
        let requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let replacement =
            std::sync::Arc::new(std::sync::Mutex::new(None::<(std::path::PathBuf, Vec<u8>)>));
        let response_requests = requests.clone();
        let response_replacement = replacement.clone();
        let response_bytes = signed.clone();
        let response = server
            .mock("GET", "/release.json")
            .with_chunked_body(move |writer| {
                response_requests.fetch_add(1, Ordering::SeqCst);
                if let Some((path, bytes)) = response_replacement.lock().unwrap().take() {
                    fs::write(path, bytes).unwrap();
                }
                std::io::Write::write_all(writer, &response_bytes)
            })
            .expect(if index == 0 { 2 } else { 1 })
            .create_async()
            .await;
        let asset = server
            .mock("GET", "/assets/a%252fb")
            .with_body(if bad_asset {
                "wrong bytes"
            } else {
                "exact bytes"
            })
            .expect(1)
            .create_async()
            .await;
        let channel = ChannelDocument {
            schema: 2,
            pack: "fixture".into(),
            channel: "stable".into(),
            sequence: 1,
            minimum_engine: ">=0.8.0-beta".into(),
            release: ChannelRelease {
                id: release.id().into(),
                url: "https://publisher.test/release.json".into(),
                maximum_bytes: signed.len() as u64,
            },
        };
        let channel_bytes =
            sign(EnvelopeKind::Channel, &channel.encode().unwrap(), &[&key]).unwrap();
        let accepted = apply(
            &engine,
            root.path(),
            SubscriptionRequest::Observe {
                envelope: channel_bytes,
                engine: semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
            },
        )
        .await;
        let governor = ResourceGovernor::new(ResourceRequest {
            jobs: 2,
            memory_bytes: 512 << 20,
            open_files: 64,
            ..Default::default()
        });
        let runtime = OperationRuntime::new(governor.clone(), 1);
        let mut expected_offer = accepted.floor.unwrap();
        if !bad_asset {
            let before = crate::test_support::file_bytes(root.path());
            let before_host = crate::test_support::file_bytes(host.path());
            let selected = root.path().to_owned();
            let selected_state = state.clone();
            let selected_transport = transport.clone();
            let mut next_channel = channel;
            next_channel.sequence = 2;
            let Preparation::Ready(next) = engine
                .prepare(
                    root.path().to_owned(),
                    SubscriptionRequest::Observe {
                        envelope: sign(
                            EnvelopeKind::Channel,
                            &next_channel.encode().unwrap(),
                            &[&key],
                        )
                        .unwrap(),
                        engine: semver::Version::parse(crate::engine::compatibility_version())
                            .unwrap(),
                    },
                )
                .await
                .unwrap()
            else {
                panic!()
            };
            let OperationPreview::Subscription(next_view) = next.view() else {
                panic!()
            };
            assert_eq!(next_view.previous_floor.as_ref(), Some(&expected_offer));
            let next_floor = next_view.record.floor.clone().unwrap();
            let next_bytes = serde_json::to_vec(&next_view.record).unwrap();
            drop(next);
            let wrong_offer = next_floor.clone();
            let mut rejected = runtime
                .start(move |mut scope| async move {
                    Ok(subscription::fetch_release(
                        &mut scope,
                        selected,
                        selected_state,
                        &selected_transport,
                        semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
                        wrong_offer,
                    )
                    .await
                    .map(|proof| proof.map(std::sync::Arc::new)))
                })
                .unwrap();
            let rejected_output = rejected.wait().await;
            let OperationOutcome::Completed(Err(error)) = &*rejected_output else {
                panic!("wrong offer must refuse")
            };
            assert!(format!("{error:#}").contains("Recorded update offer changed"));
            assert_eq!(
                requests.load(Ordering::SeqCst),
                0,
                "an unaccepted offer cannot fetch a release"
            );
            assert!(!response.matched_async().await);
            assert!(!asset.matched_async().await);
            assert_eq!(crate::test_support::file_bytes(root.path()), before);
            assert_eq!(crate::test_support::file_bytes(host.path()), before_host);
            drop(rejected_output);
            assert!(runtime.release_completed(rejected.id()));
            drop(rejected);
            if index == 0 {
                // Publish the real native-prepared next record at response time. The release
                // ID is unchanged: only comparing release IDs would miss this offer change.
                *replacement.lock().unwrap() = Some((
                    root.path().join(".empack/subscription.json"),
                    next_bytes.clone(),
                ));
                let selected = root.path().to_owned();
                let selected_state = state.clone();
                let selected_transport = transport.clone();
                let selected_offer = expected_offer.clone();
                let mut changed = runtime
                    .start(move |mut scope| async move {
                        Ok(subscription::fetch_release(
                            &mut scope,
                            selected,
                            selected_state,
                            &selected_transport,
                            semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
                            selected_offer,
                        )
                        .await
                        .map(|proof| proof.map(std::sync::Arc::new)))
                    })
                    .unwrap();
                let changed_output = changed.wait().await;
                let OperationOutcome::Completed(Err(error)) = &*changed_output else {
                    panic!("a changed offer cannot yield a release proof")
                };
                assert!(format!("{error:#}").contains("Recorded update offer changed"));
                assert_eq!(requests.load(Ordering::SeqCst), 1);
                assert!(!asset.matched_async().await);
                let mut expected_root = before;
                expected_root.insert(
                    std::path::PathBuf::from(".empack/subscription.json"),
                    next_bytes,
                );
                assert_eq!(crate::test_support::file_bytes(root.path()), expected_root);
                assert_eq!(crate::test_support::file_bytes(host.path()), before_host);
                drop(changed_output);
                assert!(runtime.release_completed(changed.id()));
                drop(changed);
                expected_offer = next_floor;
            }
        }
        let expected_sequence = expected_offer.sequence;
        let selected = root.path().to_owned();
        let mut handle = runtime
            .start(move |mut scope| async move {
                Ok(subscription::fetch_release(
                    &mut scope,
                    selected,
                    state,
                    &transport,
                    semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
                    expected_offer,
                )
                .await
                .map(|proof| proof.map(std::sync::Arc::new)))
            })
            .unwrap();
        let output = handle.wait().await;
        // Keep the output's resource owner alive while passing its proof into preparation.
        let OperationOutcome::Completed(Ok(proof)) = &*output else {
            panic!("remote selection failed")
        };
        response.assert_async().await;
        assert!(!asset.matched_async().await);
        let proof = std::sync::Arc::clone(proof);
        let Preparation::Ready(prepared) = engine
            .prepare(root.path().to_owned(), install(proof))
            .await
            .unwrap()
        else {
            panic!()
        };
        assert!(prepared.view().needs_network());
        assert!(!asset.matched_async().await);
        let grant = ExecutionGrant {
            plan: prepared.view().plan(),
            network: NetworkPermission::Allow,
            run_installer: false,
            run_runtime: false,
            replacement: prepared.view().replacement(),
        };
        let mut operation = engine.start(prepared.authorize(grant).unwrap()).unwrap();
        let result = operation.wait().await;
        if bad_asset {
            assert!(matches!(
                &*result,
                OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
            ));
            assert!(!root.path().join(".empack/instance.json").exists());
            assert!(!root.path().join("game").exists());
        } else {
            assert!(matches!(
                &*result,
                OperationOutcome::Completed(ExecutionOutcome::Completed(
                    ExecutionReceipt::Instance(_)
                ))
            ));
            assert_eq!(fs::read(&installed).unwrap(), b"exact bytes");
            assert_eq!(
                fs::read(
                    root.path()
                        .join(format!(".empack/releases/{}.json", release.id()))
                )
                .unwrap(),
                release.bytes()
            );
        }
        let record = subscription::inspect(
            root.path(),
            RecoveryReader::new(host.path().join("state")),
            &crate::application::process_runtime::Cancellation::default(),
        )
        .unwrap();
        assert_eq!(record.floor.unwrap().sequence, expected_sequence);
        asset.assert_async().await;
        drop(result);
        engine.release_completed(operation.id());
        if !bad_asset {
            fs::remove_file(&installed).unwrap();
            asset.remove_async().await;
            let repair_asset = server
                .mock("GET", "/assets/a%252fb")
                .with_body("exact bytes")
                .expect(if world { 0 } else { 1 })
                .create_async()
                .await;
            // Repair uses the completed locator after trust revocation, without selecting an update.
            apply(
                &engine,
                root.path(),
                SubscriptionRequest::ReplaceKeys { keys: vec![] },
            )
            .await;
            let snapshot = crate::engine::release::trust::SelectedSnapshot::select(
                release.bytes(),
                release.id(),
                &semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
            )
            .unwrap();
            let input = InstallInstanceRequest {
                require_subscription: false,
                conflicts: Vec::new(),
                action: crate::engine::instance::InstanceAction::Repair,
                release: crate::engine::instance::SelectedRelease::Snapshot(snapshot),
                side: crate::engine::instance::InstanceSide::Client,
                layout: None,
                choices: vec![],
                supplied: BTreeMap::new(),
                local_files: BTreeMap::new(),
                assets: None,
            };
            let Preparation::Ready(prepared) =
                engine.prepare(root.path().to_owned(), input).await.unwrap()
            else {
                panic!()
            };
            let grant = ExecutionGrant {
                plan: prepared.view().plan(),
                network: NetworkPermission::Allow,
                run_installer: false,
                run_runtime: false,
                replacement: prepared.view().replacement(),
            };
            let mut repair = engine.start(prepared.authorize(grant).unwrap()).unwrap();
            let repaired = repair.wait().await;
            assert!(matches!(
                &*repaired,
                OperationOutcome::Completed(ExecutionOutcome::Completed(
                    ExecutionReceipt::Instance(_)
                ))
            ));
            if world {
                assert!(
                    !installed.exists(),
                    "Repair must not refill an initialized world"
                );
            } else {
                assert_eq!(fs::read(&installed).unwrap(), b"exact bytes");
            }

            repair_asset.assert_async().await;
            drop(repaired);
            engine.release_completed(repair.id());
        }
        engine.shutdown().await;
        drop(output);
        runtime.release_completed(handle.id());
        drop(handle);
        runtime.shutdown().await;
        assert_eq!(governor.status().reserved, ResourceRequest::default());
    }
}

#[tokio::test]
async fn saved_subscribed_input_reverifies_enrollment_before_resume() {
    use crate::engine::{
        instance::subscription::select_release, publication::RecoveryReader, release::*,
    };
    use sha2::{Digest, Sha256};
    let root = tempfile::tempdir().unwrap();
    let host = tempfile::tempdir().unwrap();
    let state = host.path().join("state");
    let key = SigningKey::from_bytes(&[43; 32]);
    let next = SigningKey::from_bytes(&[44; 32]);
    let (empty, _) = native_release(&key, "manual");
    let mut document = empty.document().clone();
    document.files.push(ReleaseFile {
        world_root: None,
        key: "mod".into(),
        destination: "mods/a.jar".into(),
        layer: ReleaseLayer::Common,
        policy: FilePolicy::Managed,
        client: Participation::Required,
        server: Participation::Required,
        sha256: Sha256::digest(b"A")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        bytes: 1,
        readonly: false,
        executable: false,
        assertions: vec![],
        asset: None,
        source: ReleaseSource::Manual {
            instructions: "Supply A".into(),
            selection: None,
        },
    });
    let release = DecodedRelease::encode(document).unwrap();
    let envelope = sign(EnvelopeKind::Release, release.bytes(), &[&key]).unwrap();
    let (engine, _) = super::super::tests::engine(state.clone());
    apply(&engine, root.path(), enroll(&key)).await;
    let channel = ChannelDocument {
        schema: 2,
        pack: "fixture".into(),
        channel: "stable".into(),
        sequence: 1,
        minimum_engine: ">=0.8.0-beta".into(),
        release: ChannelRelease {
            id: release.id().into(),
            url: "https://publisher.test/release.json".into(),
            maximum_bytes: 64 << 10,
        },
    };
    apply(
        &engine,
        root.path(),
        SubscriptionRequest::Observe {
            envelope: sign(EnvelopeKind::Channel, &channel.encode().unwrap(), &[&key]).unwrap(),
            engine: semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
        },
    )
    .await;
    let selected = select_release(
        root.path(),
        &envelope,
        &semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
        RecoveryReader::new(state.clone()),
        &Default::default(),
    )
    .unwrap();
    let Preparation::NeedsInput(pending) = engine
        .prepare(root.path().to_owned(), install(selected))
        .await
        .unwrap()
    else {
        panic!("manual input")
    };
    engine.suspend_instance(*pending, None).await.unwrap();
    engine.shutdown().await;
    let (engine, _) = super::super::tests::engine(state.clone());
    let resumed = engine
        .resume_saved_instance(root.path().to_owned(), BTreeMap::new(), None)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(resumed.preparation, Preparation::NeedsInput(_)));
    drop(resumed);
    apply(
        &engine,
        root.path(),
        SubscriptionRequest::ReplaceKeys {
            keys: vec![next.verifying_key()],
        },
    )
    .await;
    assert!(
        engine
            .resume_saved_instance(root.path().to_owned(), BTreeMap::new(), None)
            .await
            .is_err()
    );
    assert!(!root.path().join("game/mods/a.jar").exists());
    assert!(
        engine
            .observe_pending_instance(root.path().to_owned())
            .await
            .unwrap()
            .is_some()
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn prism_channel_updates_require_seed_icons_from_native_producer() {
    use crate::engine::{
        content::{InitialObservation, SourceEvidencePolicy, verify_stream},
        instance::{InstanceLayout, subscription::select_release},
        mrpack::{
            SourceFile,
            tests::{explicitly_placed, project},
        },
        publication::RecoveryReader,
        release::{
            FilePolicy, ReleaseSource,
            producer::{NativeReleaseOptions, NativeReleasePlan},
        },
    };
    use empack_core::{
        files::FilePermissions,
        model::{ContentLayer, ExpectedContent},
        path::InstallDestination,
        requirements::{Requirement, Requirements},
    };
    // Use the same consumer-neutral producer as native exports, including its
    // default policy calculation. Do not hand-author the incoming release policy.
    let produce = |version: &str, seed: bool| {
        let initial = project(false, false);
        let mut intent = initial.intent().clone();
        let mut lock = initial.lock().clone();
        intent.roots.clear();
        lock.dependencies.clear();
        lock.coverage.clear();
        intent.metadata.version = version.into();
        intent.installation_policies.clear();
        if seed {
            intent.installation_policies.insert(
                InstallDestination::parse("icon.png")
                    .unwrap()
                    .relative()
                    .clone(),
                empack_core::instance::FilePolicy::Seed,
            );
        }
        let project = explicitly_placed(intent, lock);
        let bytes = b"publisher icon";
        let content = verify_stream(
            &mut &bytes[..],
            &ExpectedContent {
                digests: None,
                size: None,
                accepted_observation: None,
            },
            bytes.len() as u64,
            SourceEvidencePolicy::Compatibility,
            InitialObservation::Accepted,
            &Default::default(),
        )
        .unwrap();
        let source = SourceFile {
            label: "pack/icon.png".into(),
            destination: InstallDestination::parse("icon.png").unwrap(),
            layer: ContentLayer::Common,
            requirements: Requirements {
                client: Requirement::Required,
                server: Requirement::Required,
            },
            permissions: FilePermissions {
                readonly: false,
                executable: false,
            },
            content,
        };
        NativeReleasePlan::prepare(
            &project,
            &BTreeMap::new(),
            vec![source],
            NativeReleaseOptions::from_project(&project).unwrap(),
        )
        .unwrap()
    };
    let root = tempfile::tempdir().unwrap();
    let host = tempfile::tempdir().unwrap();
    let state = host.path().join("state");
    let (engine, _) = super::super::tests::engine(state.clone());
    let key = SigningKey::from_bytes(&[11; 32]);
    apply(&engine, root.path(), enroll(&key)).await;
    for (sequence, seed) in [(1, true), (2, false), (3, true)] {
        let plan = produce(&sequence.to_string(), seed);
        let document = plan.release();
        assert_eq!(
            document.document().files[0].policy,
            if seed {
                FilePolicy::Seed
            } else {
                FilePolicy::Managed
            }
        );
        let original = document.bytes().to_vec();
        let envelope = sign(EnvelopeKind::Release, &original, &[&key]).unwrap();
        apply(
            &engine,
            root.path(),
            observe_bounded(&key, sequence, document.id(), envelope.len() as u64),
        )
        .await;
        let selected = select_release(
            root.path(),
            &envelope,
            &semver::Version::parse(crate::engine::compatibility_version()).unwrap(),
            RecoveryReader::new(state.clone()),
            &Default::default(),
        )
        .unwrap();
        let mut input = install(selected);
        if sequence == 1 {
            input.layout = Some(InstanceLayout::Prism);
        }
        for file in &document.document().files {
            let ReleaseSource::Asset { path } = &file.source else {
                panic!()
            };
            let asset = plan
                .assets()
                .iter()
                .find(|(name, _)| name.as_str() == path)
                .unwrap()
                .1;
            input
                .supplied
                .insert(file.key.clone(), asset.content.clone());
        }
        let result = engine.prepare(root.path().to_owned(), input).await;
        if !seed {
            let error = result
                .err()
                .expect("Prism accepted a managed icon from a signed native release");
            let message = format!("{error:#}");
            assert!(
                message.contains("Prism") && message.contains("icon.png: seed"),
                "{message}"
            );
            assert!(
                !error.is::<crate::engine::instance::InstanceConflicts>(),
                "must fail before offering conflict decisions"
            );
            assert_eq!(
                fs::read(root.path().join(".minecraft/icon.png")).unwrap(),
                b"launcher icon"
            );
        } else {
            let Preparation::Ready(prepared) = result.unwrap() else {
                panic!()
            };
            let grant = ExecutionGrant {
                plan: prepared.view().plan(),
                replacement: prepared.view().replacement(),
                network: NetworkPermission::Offline,
                run_installer: false,
                run_runtime: false,
            };
            let mut operation = engine.start(prepared.authorize(grant).unwrap()).unwrap();
            assert!(matches!(
                &*operation.wait().await,
                OperationOutcome::Completed(ExecutionOutcome::Completed(
                    ExecutionReceipt::Instance(_)
                ))
            ));
            engine.release_completed(operation.id());
            if sequence == 1 {
                fs::write(root.path().join(".minecraft/icon.png"), b"launcher icon").unwrap();
            }
            assert_eq!(
                fs::read(root.path().join(".minecraft/icon.png")).unwrap(),
                b"launcher icon"
            );
            // Launch preparation uses the persisted Prism layout and the same
            // compatibility check; a launcher rewrite must not demand repair.
            let launch = engine
                .prepare(
                    root.path().to_owned(),
                    LaunchInstanceRequest {
                        java_runtime: false,
                        server: false,
                        expected_release: Some(document.id().into()),
                        program: std::env::current_exe().unwrap(),
                        arguments: vec![
                            "--exact".into(),
                            "engine::api::launch::tests::runtime_fixture".into(),
                            "--nocapture".into(),
                        ],
                    },
                )
                .await
                .unwrap();
            let Preparation::Ready(launch) = launch else {
                panic!()
            };
            let grant = ExecutionGrant {
                plan: launch.view().plan(),
                replacement: launch.view().replacement(),
                network: NetworkPermission::Offline,
                run_installer: false,
                run_runtime: true,
            };
            let mut running = engine.start(launch.authorize(grant).unwrap()).unwrap();
            assert!(matches!(&*running.wait().await,
                OperationOutcome::Completed(ExecutionOutcome::Completed(ExecutionReceipt::Launch(receipt))) if receipt.status.success()));
            engine.release_completed(running.id());
            assert_eq!(
                fs::read(root.path().join(".minecraft/icon.png")).unwrap(),
                b"launcher icon"
            );
        }
        assert_eq!(
            document.bytes(),
            original,
            "authenticated policy must never be rewritten"
        );
    }
    engine.shutdown().await;
}

#[tokio::test]
async fn damaged_subscription_after_restart_cannot_reset_publisher_history() {
    for damage in [
        "empty",
        "truncated",
        "schema",
        "unknown-field",
        "missing-floor",
        "missing-observation",
    ] {
        let root = tempfile::tempdir().unwrap();
        let host = tempfile::tempdir().unwrap();
        let state = host.path().join("state");
        let key = SigningKey::from_bytes(&[91; 32]);
        let (engine, _) = super::super::tests::engine(state.clone());
        apply(&engine, root.path(), enroll(&key)).await;
        let saved = apply(&engine, root.path(), observe(&key, 5, &"a".repeat(64))).await;
        assert_eq!(saved.floor.as_ref().unwrap().sequence, 5);
        engine.shutdown().await;
        let path = root.path().join(".empack/subscription.json");
        let original = fs::read(&path).unwrap();
        let mut invalid: serde_json::Value = serde_json::from_slice(&original).unwrap();
        match damage {
            "schema" => invalid["schema"] = 999.into(),
            "unknown-field" => invalid["unexpected"] = true.into(),
            "missing-floor" => invalid["floor"] = serde_json::Value::Null,
            "missing-observation" => invalid["observed"] = serde_json::Value::Null,
            "empty" | "truncated" => {}
            _ => unreachable!(),
        }
        let damaged = match damage {
            "empty" => Vec::new(),
            "truncated" => original[..original.len() / 2].to_vec(),
            _ => serde_json::to_vec(&invalid).unwrap(),
        };
        fs::write(&path, &damaged).unwrap();
        let before = crate::test_support::file_bytes(root.path());
        let before_host = crate::test_support::file_bytes(host.path());
        let (engine, _) = super::super::tests::engine(state);
        for request in [
            enroll(&key),
            observe(&key, 6, &"b".repeat(64)),
            SubscriptionRequest::ReplaceKeys { keys: vec![] },
        ] {
            let error = match engine.prepare(root.path().to_owned(), request).await {
                Err(error) => error,
                Ok(_) => panic!("damaged subscription accepted: {damage}"),
            };
            let text = format!("{error:#}");
            assert!(
                text.contains(match damage {
                    "empty" | "truncated" | "unknown-field" => "Invalid subscription record",
                    "schema" => "Unsupported subscription schema",
                    _ => "Subscription observation and floor disagree",
                }),
                "{damage}: {text}"
            );
            assert_eq!(
                crate::test_support::file_bytes(root.path()),
                before,
                "{damage}"
            );
            assert_eq!(
                crate::test_support::file_bytes(host.path()),
                before_host,
                "{damage}"
            );
        }
        // A controlled fixture restores its exact pre-damage backup. The
        // product never infers, reconstructs or resets publisher authority.
        fs::write(&path, &original).unwrap();
        let restored = apply(&engine, root.path(), observe(&key, 6, &"b".repeat(64))).await;
        assert_eq!(restored.keys, saved.keys);
        assert_eq!(restored.floor.as_ref().unwrap().sequence, 6);
        assert_eq!(
            SubscriptionRecord::decode(&fs::read(&path).unwrap())
                .unwrap()
                .floor
                .unwrap()
                .sequence,
            6
        );
        engine.shutdown().await;
    }
}
