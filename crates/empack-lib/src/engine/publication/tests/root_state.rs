use super::*;

#[test]
#[ignore = "subprocess fixture; the parent supplies owned roots and a fail-stop point"]
fn association_initialization_crash_worker() {
    let project = std::env::var_os("EMPACK_TEST_ROOT_ASSOCIATION_PROJECT")
        .expect("Owned test project required");
    let state =
        std::env::var_os("EMPACK_TEST_ROOT_ASSOCIATION_STATE").expect("Owned test state required");
    let root = ProjectReadRoot::open(Path::new(&project)).unwrap();
    let publisher = Publisher::open(Path::new(&state)).unwrap();
    let result = publisher.retain_root_association(&root);
    if std::env::var("EMPACK_TEST_ROOT_ASSOCIATION_POINT").as_deref() == Ok("locked") {
        let error = result.expect_err("A live publication owner must exclude another process");
        assert!(
            matches!(
                error.downcast_ref::<std::fs::TryLockError>(),
                Some(std::fs::TryLockError::WouldBlock)
            ),
            "{error:#}"
        );
        println!("root-association-lock-was-busy");
        return;
    }
    result.unwrap();
    panic!("Selected root-association fail-stop point did not execute");
}

#[test]
fn actual_association_initialization_process_exits_allow_safe_retry() {
    for point in ["allocated", "written", "synced", "published"] {
        let project = tempfile::tempdir().unwrap();
        fixture(project.path());
        let before = crate::test_support::file_bytes(project.path());
        let state = tempfile::tempdir().unwrap();
        let state = state.path().join("private");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "engine::publication::tests::root_state::association_initialization_crash_worker",
                "--nocapture",
            ])
            .env("EMPACK_TEST_ROOT_ASSOCIATION_PROJECT", project.path())
            .env("EMPACK_TEST_ROOT_ASSOCIATION_STATE", &state)
            .env("EMPACK_TEST_ROOT_ASSOCIATION_POINT", point)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(86), "{point} did not execute");
        let root = ProjectReadRoot::open(project.path()).unwrap();
        let publisher = Publisher::open(&state).unwrap();
        let interrupted = crate::test_support::file_bytes(&state);
        publisher
            .retain_root_association(&root)
            .unwrap_or_else(|error| {
                panic!("Retry after actual initializer exit at {point} refused: {error:#}")
            });
        let directory = publisher.find_project_state(&root).unwrap().unwrap();
        let marker = directory.read("root-identity.json").unwrap();
        publisher.retain_root_association(&root).unwrap();
        assert_eq!(directory.read("root-identity.json").unwrap(), marker);
        assert_eq!(crate::test_support::file_bytes(project.path()), before);
        let after = crate::test_support::file_bytes(&state);
        for (name, bytes) in interrupted {
            if name
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(".empack-candidate-"))
            {
                assert_eq!(
                    after.get(&name),
                    Some(&bytes),
                    "Unknown partial initialization metadata must remain retained"
                );
            }
        }
    }
}

#[test]
fn only_empty_actual_control_files_admit_unassociated_initialization() {
    for (name, bytes, allowed) in [
        ("operation.lock", b"".as_slice(), true),
        (
            "operation.lock",
            b"unknown retained bytes".as_slice(),
            false,
        ),
        ("state.lock", b"".as_slice(), false),
        ("journal.json", b"{}".as_slice(), false),
        ("runtime.json", b"{}".as_slice(), false),
        ("unknown", b"".as_slice(), false),
    ] {
        let project = tempfile::tempdir().unwrap();
        fixture(project.path());
        let host = tempfile::tempdir().unwrap();
        let publisher = Publisher::open(&host.path().join("private")).unwrap();
        let root = ProjectReadRoot::open(project.path()).unwrap();
        let key = root_key(&root).unwrap();
        publisher.host.create_dir(&key).unwrap();
        let state = publisher.host.open_dir_nofollow(&key).unwrap();
        private_directory(&state).unwrap();
        state.write(name, bytes).unwrap();
        let original = native::identity(&native::open_file(&state, name).unwrap()).unwrap();
        let result = publisher.retain_root_association(&root);
        assert_eq!(result.is_ok(), allowed, "{name}: {result:?}");
        assert_eq!(state.read(name).unwrap(), bytes);
        assert_eq!(
            native::identity(&native::open_file(&state, name).unwrap()).unwrap(),
            original
        );
        assert_eq!(state.exists("root-identity.json"), allowed);
    }
}

#[test]
fn initializer_respects_the_existing_publication_lock_and_rechecks_unknown_members() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let key = root_key(&root).unwrap();
    publisher.host.create_dir(&key).unwrap();
    let state = publisher.host.open_dir_nofollow(&key).unwrap();
    private_directory(&state).unwrap();
    let owned = lock(&state).unwrap();
    assert!(publisher.retain_root_association(&root).is_err());
    assert!(!state.exists("root-identity.json"));
    drop(owned);
    state
        .write("journal.json", b"unknown retained recovery")
        .unwrap();
    // Exercise the writer boundary directly, without depending on the earlier lookup.
    assert!(publisher.associate_project_state(&state, &root).is_err());
    assert!(!state.exists("root-identity.json"));
    assert_eq!(
        state.read("journal.json").unwrap(),
        b"unknown retained recovery"
    );
}

#[test]
fn a_directory_named_like_an_initialization_lock_is_not_control_evidence() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let key = root_key(&root).unwrap();
    publisher.host.create_dir(&key).unwrap();
    let state = publisher.host.open_dir_nofollow(&key).unwrap();
    private_directory(&state).unwrap();
    state.create_dir("operation.lock").unwrap();
    assert!(publisher.retain_root_association(&root).is_err());
    assert!(state.symlink_metadata("operation.lock").unwrap().is_dir());
    assert!(!state.exists("root-identity.json"));
}

#[test]
fn another_process_cannot_initialize_until_the_publication_owner_retires() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let before = crate::test_support::file_bytes(project.path());
    let host = tempfile::tempdir().unwrap();
    let state_path = host.path().join("private");
    let publisher = Publisher::open(&state_path).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let key = root_key(&root).unwrap();
    publisher.host.create_dir(&key).unwrap();
    let state = publisher.host.open_dir_nofollow(&key).unwrap();
    private_directory(&state).unwrap();
    let owned = lock(&state).unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "engine::publication::tests::root_state::association_initialization_crash_worker",
            "--nocapture",
        ])
        .env("EMPACK_TEST_ROOT_ASSOCIATION_PROJECT", project.path())
        .env("EMPACK_TEST_ROOT_ASSOCIATION_STATE", &state_path)
        .env("EMPACK_TEST_ROOT_ASSOCIATION_POINT", "locked")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("root-association-lock-was-busy"),
        "The exact child fixture must execute; a zero-test success is not contention evidence"
    );
    assert!(!state.exists("root-identity.json"));
    drop(owned);
    publisher.retain_root_association(&root).unwrap();
    let marker = state.read("root-identity.json").unwrap();
    publisher.retain_root_association(&root).unwrap();
    assert_eq!(state.read("root-identity.json").unwrap(), marker);
    assert!(publisher.find_project_state(&root).unwrap().is_some());
    assert_eq!(crate::test_support::file_bytes(project.path()), before);
}

#[test]
fn unrelated_history_does_not_exhaust_exact_native_root_lookup() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let key = publisher.bound_root_key(&root).unwrap();
    for index in 0..4097 {
        publisher
            .host
            .write(format!("unrelated-history-{index}"), b"")
            .unwrap();
    }
    assert_eq!(publisher.bound_root_key(&root).unwrap(), key);
    assert!(publisher.find_project_state(&root).unwrap().is_none());
    // A real association must still be found, with every unrelated entry kept.
    publisher.retain_root_association(&root).unwrap();
    assert_eq!(publisher.bound_root_key(&root).unwrap(), key);
    assert!(publisher.find_project_state(&root).unwrap().is_some());
    assert!(publisher.host.exists("unrelated-history-4096"));
}

#[test]
fn native_root_associations_render_untrusted_paths_as_data() {
    let error = UnassociatedState {
        project: "/project 日本\nfalse heading".into(),
        records: vec!["/state\nfalse action".into()],
    };
    let message = error.to_string();
    assert!(message.contains("日本\\nfalse heading"), "{message}");
    assert!(message.contains("state\\nfalse action"), "{message}");
    assert!(!message.contains("\nfalse heading"));
    assert!(!message.contains("\nfalse action"));
}

// This fixture simulates a prior device assignment in host metadata. It does not
// change the current live observation or claim an actual operating-system remount.
fn move_state_to_prior_device(publisher: &Publisher, root: &ProjectReadRoot) -> String {
    let mut prior = Binding::from(root.binding);
    prior.volume ^= 1;
    let old_key = binding_key(&prior).unwrap();
    let current_key = root_key(root).unwrap();
    let state = publisher.host.open_dir_nofollow(&current_key).unwrap();
    let marker = serde_json::json!({
        "schema": 1, "persistent": root.binding.persistent.unwrap(), "original": prior,
    });
    state
        .write("root-identity.json", serde_json::to_vec(&marker).unwrap())
        .unwrap();
    // Windows directory capabilities prevent renaming their open directory.
    // Only fixture setup changes this name; production retains the physical slot.
    drop(state);
    publisher
        .host
        .rename(&current_key, &publisher.host, &old_key)
        .unwrap();
    old_key
}

#[test]
fn native_root_associations_recover_original_state_without_moving_locks() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let host_path = host.path().join("private");
    let publisher = Publisher::open(&host_path).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    publisher
        .publish_with_hook(
            &root,
            prepare(&root),
            &Cancellation::default(),
            &mut |point| {
                if point == PublicationPoint::IntentDurable {
                    anyhow::bail!("interrupt after intent");
                }
                Ok(())
            },
        )
        .unwrap_err();
    let old_key = move_state_to_prior_device(&publisher, &root);
    let directory = publisher.host.open_dir_nofollow(&old_key).unwrap();
    let before = directory.read("journal.json").unwrap();
    let owned_lock = lock(&directory).unwrap();
    assert!(
        publisher.recovery_required(&root).unwrap(),
        "stable association must discover the original hot journal"
    );
    assert!(
        publisher
            .prepare_recovery(&root, RecoveryAction::Finish)
            .is_err(),
        "original publication lock still coordinates recovery"
    );
    assert!(!publisher.host.exists(root_key(&root).unwrap()));
    assert_eq!(directory.read("journal.json").unwrap(), before);
    drop(owned_lock);
    let prepared = publisher
        .prepare_recovery(&root, RecoveryAction::Finish)
        .unwrap()
        .unwrap();
    publisher.recover_prepared(&root, prepared).unwrap();
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"new intent"
    );
    assert_eq!(
        fs::read(project.path().join("pack/config/new.txt")).unwrap(),
        b"new content"
    );
    assert!(!publisher.host.exists(root_key(&root).unwrap()));
    assert!(!publisher.recovery_required(&root).unwrap());
}

#[test]
fn native_root_associations_preserve_runtime_evidence_and_refuse_unassociated_state() {
    for reassigned in [false, true] {
        let project = tempfile::tempdir().unwrap();
        fixture(project.path());
        let host = tempfile::tempdir().unwrap();
        let publisher = Publisher::open(&host.path().join("private")).unwrap();
        let root = ProjectReadRoot::open(project.path()).unwrap();
        // An empty directory left before association publication has no old
        // mutation/runtime evidence and can be initialized by a current writer.
        let key = root_key(&root).unwrap();
        publisher.host.create_dir(&key).unwrap();
        let empty = publisher.host.open_dir_nofollow(&key).unwrap();
        private_directory(&empty).unwrap();
        drop(empty);
        assert!(publisher.observe_runtime(&root).unwrap().is_none());
        let mut lease = publisher.lease_instance(&root).unwrap();
        lease.begin().unwrap();
        drop(lease); // Retirement was not established.
        let key = if reassigned {
            move_state_to_prior_device(&publisher, &root)
        } else {
            key
        };
        let directory = publisher.host.open_dir_nofollow(&key).unwrap();
        let marker = directory.read("root-identity.json").unwrap();
        assert!(publisher.observe_runtime(&root).unwrap().is_some());
        assert!(publisher.lease_instance(&root).is_err());
        directory.remove_file("root-identity.json").unwrap();
        let evidence = directory.read("runtime.json").unwrap();
        for failed in [
            publisher.observe_runtime(&root).err(),
            publisher.lease_instance(&root).err(),
        ] {
            let error = failed.expect("unassociated ownership must not be adopted");
            let missing = error.downcast_ref::<UnassociatedState>().unwrap();
            assert_eq!(missing.project, root.selected());
            assert_eq!(missing.records, [publisher.location.join(&key)]);
            let message = format!("{error:#}");
            assert!(message.contains("Missing directory identity:"), "{message}");
            assert!(message.contains("Keep these records"), "{message}");
            assert!(
                !message.contains("--state-dir"),
                "must not recommend bypassing recovery"
            );
        }
        assert_eq!(directory.read("runtime.json").unwrap(), evidence);
        assert!(!directory.exists("root-identity.json"));
        if reassigned {
            assert!(!publisher.host.exists(root_key(&root).unwrap()));
        }
        directory.write("root-identity.json", &marker).unwrap();
        let observed = publisher.observe_runtime(&root).unwrap().unwrap();
        publisher.acknowledge_stopped(&root, observed).unwrap();
        assert!(publisher.observe_runtime(&root).unwrap().is_none());
        assert_eq!(directory.read("root-identity.json").unwrap(), marker);
        if reassigned {
            assert!(!publisher.host.exists(root_key(&root).unwrap()));
        }
    }
}

#[test]
fn native_root_associations_reject_corrupt_foreign_and_duplicate_claims_without_effects() {
    for invalid in 0..6 {
        let project = tempfile::tempdir().unwrap();
        fixture(project.path());
        let host = tempfile::tempdir().unwrap();
        let host_path = host.path().join("private");
        let publisher = Publisher::open(&host_path).unwrap();
        let root = ProjectReadRoot::open(project.path()).unwrap();
        let state = publisher.project_state(&root).unwrap();
        state.write("unowned", b"keep").unwrap();
        let mut marker: serde_json::Value =
            serde_json::from_slice(&state.read("root-identity.json").unwrap()).unwrap();
        match invalid {
            0 => marker["schema"] = 2.into(),
            1 => marker["persistent"][0] = (root.binding.persistent.unwrap()[0] ^ 1).into(),
            2 => marker["original"]["volume"] = (root.binding.volume ^ 1).into(),
            3 => {
                let mut original = Binding::from(root.binding);
                original.volume ^= 1;
                let key = binding_key(&original).unwrap();
                publisher.host.create_dir(&key).unwrap();
                let duplicate = publisher.host.open_dir_nofollow(key).unwrap();
                let mut claim = marker.clone();
                claim["original"] = serde_json::to_value(original).unwrap();
                duplicate
                    .write("root-identity.json", serde_json::to_vec(&claim).unwrap())
                    .unwrap();
            }
            4 | 5 => {}
            _ => unreachable!(),
        }
        let bytes = if invalid == 5 {
            b"{ truncated association".to_vec()
        } else if invalid == 4 {
            vec![b' '; 1025]
        } else {
            serde_json::to_vec(&marker).unwrap()
        };
        state.write("root-identity.json", &bytes).unwrap();
        let error = match RecoveryReader::new(host_path.clone()).enter(&root) {
            Err(error) => error,
            Ok(_) => panic!("invalid association accepted: {invalid}"),
        };
        if matches!(invalid, 0 | 4 | 5) {
            let message = format!("{error:#}");
            assert!(
                message.contains("Cannot read saved operation association"),
                "{message}"
            );
            let association = host_path
                .join(root_key(&root).unwrap())
                .join("root-identity.json");
            assert!(message.contains(&format!("{association:?}")), "{message}");
        }
        assert!(
            publisher.recovery_required(&root).is_err(),
            "case {invalid}"
        );
        assert!(
            publisher
                .publish(&root, prepare(&root), &Cancellation::default())
                .is_err(),
            "case {invalid}"
        );
        assert_eq!(state.read("root-identity.json").unwrap(), bytes);
        assert_eq!(state.read("unowned").unwrap(), b"keep");
        assert_eq!(
            fs::read(project.path().join("empack.yml")).unwrap(),
            b"old intent"
        );
        assert!(!project.path().join("pack").exists());
        assert!(!state.exists("journal.json"));
        assert!(!state.exists("retention.json"));
    }
}

#[test]
fn pending_records_use_associated_parent_and_target_without_rebinding_copies() {
    use crate::engine::continuation_store::{self as store, BoundRecord, Kind};
    use empack_core::digest::ExpectedDigest;
    #[derive(Serialize, Deserialize)]
    struct Record {
        schema: u32,
        binding: store::Binding,
    }
    impl BoundRecord for Record {
        fn binding(&self) -> &store::Binding {
            &self.binding
        }
        fn schema(&self) -> u32 {
            self.schema
        }
    }
    for exists in [false, true] {
        let parent = tempfile::tempdir().unwrap();
        let target = parent.path().join("project");
        if exists {
            fixture(&target);
        }
        let host = tempfile::tempdir().unwrap();
        let state = host.path().join("private");
        let parent_root = ProjectReadRoot::open(parent.path()).unwrap();
        let target_root = exists.then(|| ProjectReadRoot::open(&target).unwrap());
        let cancel = Cancellation::default();
        assert!(
            store::observe(&state, Kind::Import, &target, &cancel)
                .unwrap()
                .is_none()
        );
        assert!(
            !state.exists(),
            "inspection cannot create identity evidence"
        );
        let mut record = Record {
            schema: 1,
            binding: store::bind_for(&state, Kind::Import, &target, &cancel)
                .unwrap()
                .1,
        };
        let saved = store::save(&state, Kind::Import, &target, &record, None, &cancel).unwrap();
        let publisher = Publisher::open(&state).unwrap();
        // Model a record saved under the prior device label. Production never
        // edits saved bindings or moves the physical coordination directory.
        record.binding.parent = move_state_to_prior_device(&publisher, &parent_root);
        if let Some(root) = &target_root {
            record.binding.project = Some(move_state_to_prior_device(&publisher, root));
        }
        let mut digest = Sha256::new();
        digest.update(record.binding.parent.as_bytes());
        digest.update([0]);
        digest.update(b"project");
        let name = format!(
            "{}.json",
            ExpectedDigest::Sha256(digest.finalize().into()).hex()
        );
        let pending = state.join("pending-imports");
        fs::remove_file(pending.join(saved.name)).unwrap();
        let bytes = serde_json::to_vec(&record).unwrap();
        fs::write(pending.join(&name), &bytes).unwrap();
        let loaded =
            store::read::<Record>(&state, Kind::Import, &target, store::MAX_RECORD, &cancel)
                .unwrap()
                .expect("saved import must remain discoverable under its associated parent");
        assert_eq!(loaded.0.name, name);
        assert_eq!(loaded.1.binding.parent, record.binding.parent);
        assert_eq!(loaded.1.binding.project, record.binding.project);
        let observed = store::observe(&state, Kind::Import, &target, &cancel)
            .unwrap()
            .unwrap();
        assert_eq!(observed.identity(), loaded.0.identity());
        assert_eq!(fs::read(pending.join(&name)).unwrap(), bytes);
        assert!(!state.join(root_key(&parent_root).unwrap()).exists());
        if let Some(root) = &target_root {
            assert!(!state.join(root_key(root).unwrap()).exists());
        }
        if exists {
            // Release the captured directory before the replacement fixture's rename.
            drop(target_root);
            fs::rename(&target, parent.path().join("original")).unwrap();
            fixture(&target);
            assert!(
                store::read::<Record>(&state, Kind::Import, &target, store::MAX_RECORD, &cancel)
                    .is_err()
            );
            assert_eq!(fs::read(pending.join(&name)).unwrap(), bytes);
        }
    }
}
