use super::*;
use crate::engine::{
    staging::MutableStage,
    verification::{VerifiedFileChange, observed_files_for, plan_files},
};
use empack_core::{
    digest::ContentId,
    files::{FilePermissions, ManagedPath},
    model::ContentLayer,
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs};
fn path(input: &str) -> PortableRelPath {
    PortableRelPath::parse(input, PathSyntax::ProjectContent).unwrap()
}
fn expected(bytes: &[u8]) -> FileContent {
    FileContent {
        content: ContentId::from_sha256(Sha256::digest(bytes).into()),
        bytes: bytes.len() as u64,
        permissions: FilePermissions {
            readonly: false,
            executable: false,
        },
    }
}
pub(crate) fn prepare(root: &ProjectReadRoot) -> VerifiedFileChange {
    let cancel = Cancellation::default();
    let snapshot = root
        .capture(
            &[path("empack.yml"), path("pack")],
            SnapshotLimits::default(),
            &cancel,
        )
        .unwrap();
    let added = ManagedPath::Content {
        layer: ContentLayer::Common,
        path: path("config/new.txt"),
    };
    let desired = BTreeMap::from([
        (ManagedPath::IntentDocument, expected(b"new intent")),
        (added, expected(b"new content")),
    ]);
    let observed = observed_files_for(&snapshot, desired.keys().cloned()).unwrap();
    let plan = plan_files(&observed, &desired, &BTreeSet::new()).unwrap();
    let mut stage = MutableStage::from_snapshot(root, &snapshot, &cancel).unwrap();
    stage
        .write(&path("empack.yml"), &mut &b"new intent"[..], 10, &cancel)
        .unwrap();
    stage
        .write(
            &path("pack/config/new.txt"),
            &mut &b"new content"[..],
            11,
            &cancel,
        )
        .unwrap();
    let frozen = stage.freeze(SnapshotLimits::default(), &cancel).unwrap();
    VerifiedFileChange::verify(snapshot, plan, frozen).unwrap()
}
fn fixture(project: &Path) {
    fs::create_dir_all(project).unwrap();
    fs::write(project.join("empack.yml"), b"old intent").unwrap();
}

#[test]
fn publishes_new_ancestors_and_replacements_then_verifies_and_retains_receipt() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    assert!(!publisher.recovery_required(&root).unwrap());
    assert_eq!(
        fs::read_dir(state.path().join("private")).unwrap().count(),
        0,
        "read gate must not create state"
    );
    let receipt = publisher
        .publish(&root, prepare(&root), &Cancellation::default())
        .unwrap();
    assert_eq!(receipt.changed_files, 2);
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"new intent"
    );
    assert_eq!(
        fs::read(project.path().join("pack/config/new.txt")).unwrap(),
        b"new content"
    );
    assert!(!publisher.recovery_required(&root).unwrap());
    assert_eq!(publisher.recover(&root).unwrap(), receipt);
    let state = publisher.project_state(&root).unwrap();
    let retained = state.open_dir_nofollow(receipt.operation).unwrap();
    assert!(!retained.exists("before-0"));
}

#[test]
fn committed_publication_retires_images_without_waiting_for_another_operation() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let receipt = publisher
        .publish(&root, prepare(&root), &Cancellation::default())
        .unwrap();
    let state = publisher.project_state(&root).unwrap();
    let retained = state.open_dir_nofollow(&receipt.operation).unwrap();
    assert!(
        !retained.exists("after-0"),
        "completed forward image leaked"
    );
    assert!(
        !retained.exists("after-1"),
        "completed new-file image leaked"
    );
    assert!(
        !retained.exists("before-0"),
        "settled preimages are not a supported undo record"
    );
    assert!(load_journal(&state).unwrap().unwrap().committed);
    assert_eq!(receipt.payload_retirement, Some(PayloadRetirement::Retired));
    assert!(!publisher.recovery_required(&root).unwrap());
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"new intent"
    );
    assert_eq!(
        fs::read(project.path().join("pack/config/new.txt")).unwrap(),
        b"new content"
    );
}

#[test]
fn forward_retirement_failure_preserves_committed_result_and_preflights_all_copies() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let receipt = publisher
        .publish_with_hook(
            &root,
            prepare(&root),
            &Cancellation::default(),
            &mut |point| {
                if point == PublicationPoint::Committed {
                    let state = publisher.project_state(&root)?;
                    let journal = load_journal(&state)?.unwrap();
                    let retained = state.open_dir_nofollow(&journal.operation)?;
                    // An owned fault changes the second candidate after target verification.
                    retained.write("after-1", b"unexpected private bytes")?;
                }
                Ok(())
            },
        )
        .unwrap();
    let state = publisher.project_state(&root).unwrap();
    let retained = state.open_dir_nofollow(&receipt.operation).unwrap();
    assert!(matches!(
        receipt.payload_retirement,
        Some(PayloadRetirement::Pending { .. })
    ));
    assert!(
        receipt
            .retirement_warning()
            .unwrap()
            .contains("Do not repeat publication")
    );
    assert!(load_journal(&state).unwrap().unwrap().committed);
    assert!(!publisher.recovery_required(&root).unwrap());
    assert_eq!(
        retained.read("after-0").unwrap(),
        b"new intent",
        "whole set preflight precedes any removal"
    );
    assert_eq!(
        retained.read("after-1").unwrap(),
        b"unexpected private bytes"
    );
    assert_eq!(retained.read("before-0").unwrap(), b"old intent");
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"new intent"
    );
    assert_eq!(
        fs::read(project.path().join("pack/config/new.txt")).unwrap(),
        b"new content"
    );
}

#[test]
fn partial_forward_retirement_retries_cleanup_without_replaying_publication() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let receipt = publisher
        .publish_with_hook(
            &root,
            prepare(&root),
            &Cancellation::default(),
            &mut |point| {
                if point == PublicationPoint::RecoveryImageRetired {
                    anyhow::bail!("injected partial cleanup failure");
                }
                Ok(())
            },
        )
        .unwrap();
    assert!(
        receipt
            .retirement_warning()
            .unwrap()
            .contains("injected partial cleanup failure")
    );
    assert!(matches!(
        receipt.payload_retirement,
        Some(PayloadRetirement::Pending {
            removed_files: 1,
            removed_bytes: 10,
            ..
        })
    ));
    let state = publisher.project_state(&root).unwrap();
    let retained = state.open_dir_nofollow(&receipt.operation).unwrap();
    assert!(!retained.exists("after-0"));
    assert!(retained.exists("after-1"));
    assert!(load_journal(&state).unwrap().unwrap().committed);
    fs::write(project.path().join("empack.yml"), b"later user edit").unwrap();
    let settled = publisher.recover(&root).unwrap(); // owning cleanup path, not the public recover selector
    assert_eq!(settled.payload_retirement, Some(PayloadRetirement::Retired));
    assert!(!retained.exists("after-1"));
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"later user edit"
    );
    assert!(!retained.exists("before-0"));
}

#[test]
fn forward_retirement_rechecks_physical_identity_even_for_equal_bytes() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let mut changed = false;
    let receipt = publisher
        .publish_with_hook(
            &root,
            prepare(&root),
            &Cancellation::default(),
            &mut |point| {
                if point == PublicationPoint::RecoveryImageVerified && !changed {
                    changed = true;
                    let state = publisher.project_state(&root)?;
                    let journal = load_journal(&state)?.unwrap();
                    let retained = state.open_dir_nofollow(&journal.operation)?;
                    retained.rename("after-0", &retained, "unowned-original")?;
                    retained.write("after-0", b"new intent")?;
                }
                Ok(())
            },
        )
        .unwrap();
    assert!(
        receipt
            .retirement_warning()
            .unwrap()
            .contains("changed before retirement")
    );
    let state = publisher.project_state(&root).unwrap();
    let retained = state.open_dir_nofollow(&receipt.operation).unwrap();
    assert_eq!(retained.read("after-0").unwrap(), b"new intent");
    assert_eq!(retained.read("unowned-original").unwrap(), b"new intent");
    assert!(retained.exists("after-1"));
}

#[test]
fn forward_retirement_holds_shared_backing_without_modifying_any_alias() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let receipt = publisher
        .publish_with_hook(
            &root,
            prepare(&root),
            &Cancellation::default(),
            &mut |point| {
                if point == PublicationPoint::Committed {
                    let state = publisher.project_state(&root)?;
                    let journal = load_journal(&state)?.unwrap();
                    fs::hard_link(
                        host.path()
                            .join("private")
                            .join(root_key(&root)?)
                            .join(journal.operation)
                            .join("after-0"),
                        host.path().join("shared-copy"),
                    )?;
                }
                Ok(())
            },
        )
        .unwrap();
    assert!(
        receipt
            .retirement_warning()
            .unwrap()
            .contains("another hardlink")
    );
    assert_eq!(
        fs::read(host.path().join("shared-copy")).unwrap(),
        b"new intent"
    );
    let state = publisher.project_state(&root).unwrap();
    let retained = state.open_dir_nofollow(&receipt.operation).unwrap();
    assert!(retained.exists("after-0"));
    assert!(retained.exists("after-1"));
}

#[test]
fn unknown_retained_members_hold_all_images_without_converting_success_to_failure() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let receipt = publisher
        .publish_with_hook(
            &root,
            prepare(&root),
            &Cancellation::default(),
            &mut |point| {
                if point == PublicationPoint::Committed {
                    let state = publisher.project_state(&root)?;
                    let journal = load_journal(&state)?.unwrap();
                    state
                        .open_dir_nofollow(journal.operation)?
                        .write("unowned", b"keep this unknown object")?;
                }
                Ok(())
            },
        )
        .unwrap();
    assert!(
        receipt
            .retirement_warning()
            .unwrap()
            .contains("Unknown retained object")
    );
    assert!(matches!(
        receipt.payload_retirement,
        Some(PayloadRetirement::Pending {
            removed_files: 0,
            removed_bytes: 0,
            ..
        })
    ));
    let state = publisher.project_state(&root).unwrap();
    let retained = state.open_dir_nofollow(receipt.operation).unwrap();
    assert_eq!(
        retained.read("unowned").unwrap(),
        b"keep this unknown object"
    );
    assert_eq!(retained.read("before-0").unwrap(), b"old intent");
    assert_eq!(retained.read("after-0").unwrap(), b"new intent");
    assert!(load_journal(&state).unwrap().unwrap().committed);
    assert!(!publisher.recovery_required(&root).unwrap());
}

#[test]
fn old_publication_receipts_do_not_invent_retirement_knowledge() {
    let old = serde_json::json!({"disposition":"published","operation":"op-old","changed_files":2,
        "directory_synced":false,"executable_bits_verified":false});
    let receipt: PublicationReceipt = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(receipt.payload_retirement, None);
    assert_eq!(serde_json::to_value(&receipt).unwrap(), old);
    let mut observed = receipt.clone();
    observed.payload_retirement = Some(PayloadRetirement::Pending {
        diagnostic: "Publication committed; cleanup pending; do not repeat publication".into(),
        removed_files: 1,
        removed_bytes: 10,
    });
    let encoded = serde_json::to_value(&observed).unwrap();
    assert_eq!(encoded["disposition"], "published");
    assert_eq!(encoded["payload_retirement"]["status"], "pending");
    assert_eq!(encoded["payload_retirement"]["removed_files"], 1);
    assert_eq!(encoded["payload_retirement"]["removed_bytes"], 10);
    assert!(
        observed
            .retirement_warning()
            .unwrap()
            .contains("do not repeat")
    );
    assert_eq!(
        serde_json::from_value::<PublicationReceipt>(encoded).unwrap(),
        observed
    );
    observed.payload_retirement = Some(PayloadRetirement::Retired);
    assert!(observed.retirement_warning().is_none());
    assert_eq!(observed.disposition, PublicationDisposition::Published);
}

#[test]
fn restored_subset_retires_original_image_indices_without_losing_receipts() {
    for point in [
        PublicationPoint::IntentDurable,
        PublicationPoint::TargetChanged,
    ] {
        let project = tempfile::tempdir().unwrap();
        fixture(project.path());
        let host = tempfile::tempdir().unwrap();
        let publisher = Publisher::open(&host.path().join("private")).unwrap();
        let root = ProjectReadRoot::open(project.path()).unwrap();
        publisher
            .publish_with_hook(&root, prepare(&root), &Cancellation::default(), &mut |at| {
                if at == point {
                    anyhow::bail!("owned interruption before full forward publication");
                }
                Ok(())
            })
            .unwrap_err();
        let receipt = publisher.restore_before_images(&root).unwrap();
        assert_eq!(receipt.disposition, PublicationDisposition::Restored);
        assert_eq!(
            fs::read(project.path().join("empack.yml")).unwrap(),
            b"old intent"
        );
        assert!(!project.path().join("pack/config/new.txt").exists());
        assert_eq!(
            receipt.payload_retirement,
            Some(PayloadRetirement::Retired),
            "restoring a strict subset must retain original copy provenance"
        );
        let state = publisher.project_state(&root).unwrap();
        let journal = load_journal(&state).unwrap().unwrap();
        assert!(journal.committed && journal.restoring);
        let retained = state.open_dir_nofollow(&receipt.operation).unwrap();
        assert_eq!(retained.entries().unwrap().count(), 0);
    }
}

pub(crate) fn committed_retirement_fixture(project: &Path, state: &Path) {
    fixture(project);
    let publisher = Publisher::open(state).unwrap();
    let root = ProjectReadRoot::open(project).unwrap();
    leave_committed_images(&publisher, &root);
}

fn leave_committed_images(publisher: &Publisher, root: &ProjectReadRoot) {
    publisher
        .publish_with_hook(root, prepare(root), &Cancellation::default(), &mut |at| {
            if at == PublicationPoint::Committed {
                anyhow::bail!("owned fixture stops before automatic retirement");
            }
            Ok(())
        })
        .unwrap_err();
    assert!(!publisher.recovery_required(root).unwrap());
}

#[test]
fn prepared_payload_retirement_is_read_only_bound_to_root_and_idempotent() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    leave_committed_images(&publisher, &root);
    let before = crate::test_support::file_bytes(host.path());
    let project_before = crate::test_support::file_bytes(project.path());
    let plan = publisher
        .prepare_payload_retirement(&root, &Cancellation::default())
        .unwrap()
        .unwrap();
    assert_eq!(plan.files().count(), 3);
    assert!(plan.bytes() > 0);
    assert_eq!(crate::test_support::file_bytes(host.path()), before);
    assert_eq!(
        crate::test_support::file_bytes(project.path()),
        project_before
    );
    let other = tempfile::tempdir().unwrap();
    let wrong = ProjectReadRoot::open(other.path()).unwrap();
    assert!(
        publisher
            .retire_prepared_payloads(&wrong, plan, &Cancellation::default())
            .is_err()
    );
    assert_eq!(crate::test_support::file_bytes(host.path()), before);
    let state = publisher.project_state(&root).unwrap();
    let journal = state.read("journal.json").unwrap();
    let plan = publisher
        .prepare_payload_retirement(&root, &Cancellation::default())
        .unwrap()
        .unwrap();
    let operation = plan.operation().to_owned();
    let receipt = publisher
        .retire_prepared_payloads(&root, plan, &Cancellation::default())
        .unwrap();
    assert_eq!(receipt.publication.operation, operation);
    assert_eq!(
        receipt.publication.payload_retirement,
        Some(PayloadRetirement::Retired)
    );
    assert_eq!(receipt.removed_files, 3);
    assert!(receipt.removed_bytes > 0);
    assert_eq!(state.read("journal.json").unwrap(), journal);
    assert_eq!(
        crate::test_support::file_bytes(project.path()),
        project_before
    );
    let plan = publisher
        .prepare_payload_retirement(&root, &Cancellation::default())
        .unwrap()
        .unwrap();
    assert_eq!(plan.bytes(), 0);
    assert_eq!(plan.files().count(), 0);
    let repeated = publisher
        .retire_prepared_payloads(&root, plan, &Cancellation::default())
        .unwrap();
    assert_eq!((repeated.removed_files, repeated.removed_bytes), (0, 0));
}

#[test]
fn prepared_payload_retirement_refuses_equal_byte_replacement_and_busy_owner() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    leave_committed_images(&publisher, &root);
    let plan = publisher
        .prepare_payload_retirement(&root, &Cancellation::default())
        .unwrap()
        .unwrap();
    let state = publisher.project_state(&root).unwrap();
    let operation = plan.operation().to_owned();
    let retained = state.open_dir_nofollow(&operation).unwrap();
    let bytes = retained.read("after-0").unwrap();
    // Keep the original inode alive while a byte-identical substitute takes its name.
    retained.rename("after-0", &state, "held-original").unwrap();
    retained.write("after-0", &bytes).unwrap();
    let before = crate::test_support::file_bytes(host.path());
    assert!(
        publisher
            .retire_prepared_payloads(&root, plan, &Cancellation::default())
            .is_err()
    );
    assert_eq!(crate::test_support::file_bytes(host.path()), before);
    let plan = publisher
        .prepare_payload_retirement(&root, &Cancellation::default())
        .unwrap()
        .unwrap();
    let lock = native::open_file(&state, "operation.lock").unwrap();
    lock.try_lock_shared().unwrap();
    assert!(
        publisher
            .retire_prepared_payloads(&root, plan, &Cancellation::default())
            .is_err()
    );
    assert_eq!(crate::test_support::file_bytes(host.path()), before);
    drop(lock);
    let journal = load_journal(&state).unwrap().unwrap();
    let (_, expected) =
        retention::observe_images(&state, &journal, &Cancellation::default()).unwrap();
    retained.remove_file("after-0").unwrap();
    let before = crate::test_support::file_bytes(host.path());
    let (observation, files, bytes) =
        retention::settle_selected_payloads(&state, &journal, &mut |_| Ok(()), Some(&expected));
    assert!(matches!(observation, PayloadRetirement::Pending { .. }));
    assert_eq!((files, bytes), (0, 0));
    assert_eq!(crate::test_support::file_bytes(host.path()), before);
}

#[test]
fn payload_retirement_preview_refuses_active_recovery_without_creating_state() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let before = crate::test_support::file_bytes(host.path());
    assert!(
        publisher
            .prepare_payload_retirement(&root, &Cancellation::default())
            .unwrap()
            .is_none()
    );
    assert_eq!(crate::test_support::file_bytes(host.path()), before);
    publisher
        .publish_with_hook(&root, prepare(&root), &Cancellation::default(), &mut |at| {
            if at == PublicationPoint::IntentDurable {
                anyhow::bail!("keep active recovery");
            }
            Ok(())
        })
        .unwrap_err();
    let before = crate::test_support::file_bytes(host.path());
    assert!(
        publisher
            .prepare_payload_retirement(&root, &Cancellation::default())
            .is_err()
    );
    assert_eq!(crate::test_support::file_bytes(host.path()), before);
}

#[test]
fn active_recovery_images_cannot_be_retired() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    assert!(
        publisher
            .publish_with_hook(
                &root,
                prepare(&root),
                &Cancellation::default(),
                &mut |point| {
                    if point == PublicationPoint::IntentDurable {
                        anyhow::bail!("retain active recovery");
                    }
                    Ok(())
                }
            )
            .is_err()
    );
    let state = publisher.project_state(&root).unwrap();
    let journal = load_journal(&state).unwrap().unwrap();
    let _lock = lock(&state).unwrap();
    let result = retention::settle_payloads(&state, &journal, &mut |_| Ok(()));
    assert!(matches!(result, PayloadRetirement::Pending { .. }));
    let retained = state.open_dir_nofollow(&journal.operation).unwrap();
    assert_eq!(retained.read("before-0").unwrap(), b"old intent");
    assert_eq!(retained.read("after-0").unwrap(), b"new intent");
    assert!(publisher.recovery_required(&root).unwrap());
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"old intent"
    );
}

#[test]
fn explicit_reclamation_of_settled_legacy_images_preserves_receipt_and_is_idempotent() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&host.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    assert!(
        publisher
            .publish_with_hook(
                &root,
                prepare(&root),
                &Cancellation::default(),
                &mut |point| {
                    if point == PublicationPoint::Committed {
                        anyhow::bail!("stop before staging retirement");
                    }
                    Ok(())
                }
            )
            .is_err()
    );
    let state = publisher.project_state(&root).unwrap();
    let journal_bytes = state.read("journal.json").unwrap();
    let journal = load_journal(&state).unwrap().unwrap();
    assert!(journal.committed);
    assert!(publisher.reclaim_committed(&root).unwrap() > 0);
    assert_eq!(publisher.reclaim_committed(&root).unwrap(), 0);
    assert_eq!(state.read("journal.json").unwrap(), journal_bytes);
    let mut expected = receipt(&journal);
    expected.payload_retirement = Some(PayloadRetirement::Retired);
    assert_eq!(publisher.recover(&root).unwrap(), expected);
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"new intent"
    );
}

#[test]
fn stale_base_and_missing_candidate_never_publish() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let prepared = prepare(&root);
    fs::write(project.path().join("empack.yml"), b"external edit").unwrap();
    assert!(
        publisher
            .publish(&root, prepared, &Cancellation::default())
            .is_err()
    );
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"external edit"
    );
    assert!(!project.path().join("pack").exists());
    assert!(!publisher.recovery_required(&root).unwrap());
}

#[test]
fn progress_flags_do_not_authorize_overwriting_an_external_edit() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let error = publisher.publish_with_hook(
        &root,
        prepare(&root),
        &Cancellation::default(),
        &mut |point| {
            if point == PublicationPoint::TargetChanged {
                anyhow::bail!("injected crash");
            }
            Ok(())
        },
    );
    assert!(error.is_err());
    assert!(publisher.recovery_required(&root).unwrap());
    let report = crate::engine::status::inspect_workspace(
        project.path(),
        &state.path().join("private"),
        None,
        &Cancellation::default(),
    )
    .unwrap();
    assert!(
        report.contexts.is_empty(),
        "status must not read partially published documents"
    );
    assert_eq!(report.findings[0].code, "publication-recovery-required");
    assert_eq!(report.findings[0].next, ["recover", "inspect"]);
    assert!(
        publisher.recovery_required(&root).unwrap(),
        "status must not recover"
    );
    fs::write(project.path().join("empack.yml"), b"user edit!").unwrap();
    assert!(publisher.recover(&root).is_err());
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"user edit!"
    );
    assert!(!project.path().join("pack").exists());
}

#[test]
fn actual_process_crashes_recover_at_every_durable_boundary() {
    for (point, occurrence) in [
        (PublicationPoint::RecoveryDataDurable, 1),
        (PublicationPoint::IntentDurable, 1),
        (PublicationPoint::SiblingWritten, 1),
        (PublicationPoint::SiblingSynced, 1),
        (PublicationPoint::TargetChanged, 1),
        (PublicationPoint::DirectorySynced, 1),
        (PublicationPoint::ProgressDurable, 1),
        (PublicationPoint::Verified, 1),
        (PublicationPoint::Committed, 1),
        (PublicationPoint::RecoveryImageVerified, 1),
        (PublicationPoint::RecoveryImageRetired, 1),
        (PublicationPoint::RecoveryImageRetired, 2),
        (PublicationPoint::SiblingWritten, 2),
        (PublicationPoint::SiblingSynced, 2),
        (PublicationPoint::TargetChanged, 2),
        (PublicationPoint::ProgressDurable, 2),
    ] {
        let project = tempfile::tempdir().unwrap();
        fixture(project.path());
        let state = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "engine::publication::tests::crash_worker",
                "--nocapture",
            ])
            .env("EMPACK_PUBLICATION_CRASH_PROJECT", project.path())
            .env(
                "EMPACK_PUBLICATION_CRASH_STATE",
                state.path().join("private"),
            )
            .env("EMPACK_PUBLICATION_CRASH_POINT", format!("{point:?}"))
            .env(
                "EMPACK_PUBLICATION_CRASH_OCCURRENCE",
                occurrence.to_string(),
            )
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::inherit())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(86), "worker failed before {point:?}");
        let root = ProjectReadRoot::open(project.path()).unwrap();
        let publisher = Publisher::open(&state.path().join("private")).unwrap();
        if point == PublicationPoint::RecoveryDataDurable {
            assert!(!publisher.recovery_required(&root).unwrap());
            assert_eq!(
                fs::read(project.path().join("empack.yml")).unwrap(),
                b"old intent"
            );
            assert!(!project.path().join("pack").exists());
            let directory = publisher.project_state(&root).unwrap();
            let abandoned: serde_json::Value =
                serde_json::from_slice(&directory.read("retention.json").unwrap()).unwrap();
            let abandoned = abandoned["operation"].as_str().unwrap();
            assert!(directory.exists(abandoned));
            publisher
                .publish(&root, prepare(&root), &Cancellation::default())
                .unwrap();
            assert!(
                !directory.exists(abandoned),
                "pre-intent copies leaked after restart"
            );
        } else {
            publisher.recover(&root).unwrap();
            assert!(!publisher.recovery_required(&root).unwrap());
            assert_eq!(
                fs::read(project.path().join("empack.yml")).unwrap(),
                b"new intent"
            );
            assert_eq!(
                fs::read(project.path().join("pack/config/new.txt")).unwrap(),
                b"new content"
            );
        }
    }
}
#[test]
fn crash_worker() {
    let Some(project) = std::env::var_os("EMPACK_PUBLICATION_CRASH_PROJECT") else {
        return;
    };
    let state = std::env::var_os("EMPACK_PUBLICATION_CRASH_STATE").unwrap();
    let point = std::env::var("EMPACK_PUBLICATION_CRASH_POINT").unwrap();
    let occurrence: u32 = std::env::var("EMPACK_PUBLICATION_CRASH_OCCURRENCE")
        .unwrap()
        .parse()
        .unwrap();
    let mut seen = 0;
    let publisher = Publisher::open(Path::new(&state)).unwrap();
    let root = ProjectReadRoot::open(Path::new(&project)).unwrap();
    let mut hook = |actual| {
        if format!("{actual:?}") == point {
            seen += 1;
            if seen == occurrence {
                std::process::exit(86);
            }
        }
        Ok(())
    };
    if std::env::var_os("EMPACK_PUBLICATION_RESTORE").is_some() {
        publisher.restore_with_hook(&root, &mut hook).unwrap();
    } else {
        publisher
            .publish_with_hook(
                &root,
                if std::env::var_os("EMPACK_PUBLICATION_AUTHORING").is_some() {
                    prepare_authoring(&root)
                } else {
                    prepare(&root)
                },
                &Cancellation::default(),
                &mut hook,
            )
            .unwrap();
    }
    panic!("crash point not reached");
}

fn authoring_documents(next: bool) -> BTreeMap<ManagedPath, Vec<u8>> {
    use crate::engine::{
        documents::DocumentCodec,
        mrpack::tests::{explicitly_placed, project},
    };
    let base = project(false, false);
    let mut intent = base.intent().clone();
    if next {
        intent.metadata.name = "Updated pack".into();
    }
    let mut lock = base.lock().clone();
    if next {
        let dependency = lock.dependencies.values_mut().next().unwrap();
        let mut files = dependency.files.as_slice().to_vec();
        let mut placements = files[0].placements.as_slice().to_vec();
        placements[0].destination =
            empack_core::path::InstallDestination::parse("resourcepacks/moved.zip").unwrap();
        files[0].placements = empack_core::model::NonEmpty::new(placements).unwrap();
        dependency.files = empack_core::model::NonEmpty::new(files).unwrap();
    }
    let value = explicitly_placed(intent, lock);
    let author = DocumentCodec.encode_authoring(value.intent()).unwrap();
    BTreeMap::from([
        (ManagedPath::IntentDocument, author.intent),
        (ManagedPath::BindingsDocument, author.bindings.unwrap()),
        (
            ManagedPath::LockDocument,
            DocumentCodec.encode_lock(&value).unwrap(),
        ),
    ])
}
fn prepare_authoring(root: &ProjectReadRoot) -> VerifiedFileChange {
    prepare_files(root, authoring_documents(true))
}
fn prepare_files(
    root: &ProjectReadRoot,
    documents: BTreeMap<ManagedPath, Vec<u8>>,
) -> VerifiedFileChange {
    let cancel = Cancellation::default();
    let paths: Vec<_> = documents
        .keys()
        .map(|key| ProjectLayout::path(key).unwrap())
        .collect();
    let snapshot = root
        .capture(&paths, SnapshotLimits::default(), &cancel)
        .unwrap();
    let desired = documents
        .iter()
        .map(|(key, bytes)| (key.clone(), expected(bytes)))
        .collect();
    let observed = observed_files_for(&snapshot, documents.keys().cloned()).unwrap();
    let plan = plan_files(&observed, &desired, &BTreeSet::new()).unwrap();
    let mut stage = MutableStage::from_snapshot(root, &snapshot, &cancel).unwrap();
    for (key, bytes) in documents {
        stage
            .write(
                &ProjectLayout::path(&key).unwrap(),
                &mut bytes.as_slice(),
                bytes.len() as u64,
                &cancel,
            )
            .unwrap();
    }
    VerifiedFileChange::verify(
        snapshot,
        plan,
        stage.freeze(SnapshotLimits::default(), &cancel).unwrap(),
    )
    .unwrap()
}

#[test]
fn interrupted_trust_rotation_recovers_keys_without_resetting_observation_or_floor() {
    use crate::engine::{
        instance::subscription::SubscriptionRecord,
        release::{
            self,
            trust::{ChannelDocument, ChannelRelease, EnvelopeKind, PublisherTrust, sign},
        },
    };
    use ed25519_dalek::SigningKey;
    let key = SigningKey::from_bytes(&[86; 32]);
    let next = SigningKey::from_bytes(&[87; 32]);
    let engine_version = semver::Version::parse("0.8.0-beta").unwrap();
    let document = ChannelDocument {
        schema: 2,
        pack: "fixture".into(),
        channel: "stable".into(),
        sequence: 7,
        minimum_engine: ">=0.8.0-beta".into(),
        release: ChannelRelease {
            id: "a".repeat(64),
            url: "https://publisher.test/release.json".into(),
            maximum_bytes: 1024,
        },
    };
    let envelope = sign(EnvelopeKind::Channel, &document.encode().unwrap(), &[&key]).unwrap();
    let trust = PublisherTrust::enroll(
        "fixture".into(),
        "https://publisher.test",
        vec![key.verifying_key()],
    )
    .unwrap();
    let floor = trust
        .channel(&envelope, "stable", &engine_version, None)
        .unwrap()
        .floor()
        .clone();
    for point in [
        PublicationPoint::IntentDurable,
        PublicationPoint::TargetChanged,
        PublicationPoint::Committed,
    ] {
        for restore in [false, true] {
            if restore && point == PublicationPoint::Committed {
                continue; // A committed effect needs a new planned change, not restoration.
            }
            let project = tempfile::tempdir().unwrap();
            let state = tempfile::tempdir().unwrap();
            fs::create_dir(project.path().join(".empack")).unwrap();
            fs::write(
                project.path().join("player notes.txt"),
                b"retain player work",
            )
            .unwrap();
            let root = ProjectReadRoot::open(project.path()).unwrap();
            let publisher = Publisher::open(&state.path().join("private")).unwrap();
            let initial = SubscriptionRecord {
                schema: 1,
                root: publisher.bound_root_key(&root).unwrap(),
                pack: "fixture".into(),
                channel: "stable".into(),
                url: "https://publisher.test/stable.json".into(),
                keys: vec![release::hex(key.verifying_key().as_bytes())],
                floor: Some(floor.clone()),
                observed: Some(String::from_utf8(envelope.clone()).unwrap()),
            };
            let mut rotated = initial.clone();
            rotated.keys = vec![release::hex(next.verifying_key().as_bytes())];
            let before = serde_json::to_vec(&initial).unwrap();
            let after = serde_json::to_vec(&rotated).unwrap();
            SubscriptionRecord::decode(&before).unwrap();
            SubscriptionRecord::decode(&after).unwrap();
            let path = project.path().join(".empack/subscription.json");
            fs::write(&path, &before).unwrap();
            let change = prepare_files(
                &root,
                BTreeMap::from([(ManagedPath::InstanceSubscription, after.clone())]),
            );
            let mut reached = false;
            let failure =
                publisher.publish_with_hook(&root, change, &Cancellation::default(), &mut |at| {
                    if at == point {
                        reached = true;
                        anyhow::bail!("injected trust publication interruption");
                    }
                    Ok(())
                });
            assert!(reached && failure.is_err(), "did not reach {point:?}");
            assert_eq!(
                publisher.recovery_required(&root).unwrap(),
                point != PublicationPoint::Committed
            );
            drop(publisher);
            drop(root);
            // Reopen native handles and durable state before choosing recovery.
            let root = ProjectReadRoot::open(project.path()).unwrap();
            let publisher = Publisher::open(&state.path().join("private")).unwrap();
            let receipt = if restore {
                publisher.restore_before_images(&root).unwrap()
            } else {
                publisher.recover(&root).unwrap()
            };
            assert_eq!(
                publisher.recover(&root).unwrap(),
                receipt,
                "recovery must be idempotent"
            );
            assert!(!publisher.recovery_required(&root).unwrap());
            let bytes = fs::read(&path).unwrap();
            assert_eq!(bytes, if restore { before } else { after });
            let recovered = SubscriptionRecord::decode(&bytes).unwrap();
            assert_eq!(recovered.floor.as_ref().unwrap(), &floor);
            assert_eq!(recovered.observed.as_deref().unwrap().as_bytes(), &envelope);
            assert_eq!(recovered.root, publisher.bound_root_key(&root).unwrap());
            assert_eq!(recovered.pack, "fixture");
            assert_eq!(recovered.channel, "stable");
            assert_eq!(recovered.url, "https://publisher.test/stable.json");
            assert_eq!(
                recovered.authenticated_channel(&engine_version).is_ok(),
                restore,
                "old metadata must be reverified against the recovered keys"
            );
            let selected_key = if restore { &key } else { &next };
            let mut offered = document.clone();
            for sequence in [6, 8] {
                offered.sequence = sequence;
                let signed = sign(
                    EnvelopeKind::Channel,
                    &offered.encode().unwrap(),
                    &[selected_key],
                )
                .unwrap();
                let result = recovered.trust().unwrap().channel(
                    &signed,
                    "stable",
                    &engine_version,
                    recovered.floor.as_ref(),
                );
                if sequence == 6 {
                    assert_eq!(
                        result
                            .err()
                            .expect("retained floor rejects replay")
                            .to_string(),
                        "Channel sequence replay rejected"
                    );
                } else {
                    assert!(result.is_ok(), "recovered key must admit fresh evidence");
                }
            }
            assert_eq!(
                fs::read(&path).unwrap(),
                bytes,
                "verification must not rewrite trust"
            );
            assert_eq!(
                fs::read(project.path().join("player notes.txt")).unwrap(),
                b"retain player work"
            );
            assert!(!project.path().join("game").exists());
        }
    }
}
#[test]
fn interrupted_author_bindings_and_lock_publication_recovers_one_composed_revision() {
    use crate::engine::documents::DocumentCodec;
    for occurrence in 1..=3 {
        let project = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        for (key, bytes) in authoring_documents(false) {
            fs::write(
                project
                    .path()
                    .join(ProjectLayout::path(&key).unwrap().as_str()),
                bytes,
            )
            .unwrap();
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "engine::publication::tests::crash_worker",
                "--nocapture",
            ])
            .env("EMPACK_PUBLICATION_CRASH_PROJECT", project.path())
            .env(
                "EMPACK_PUBLICATION_CRASH_STATE",
                state.path().join("private"),
            )
            .env("EMPACK_PUBLICATION_CRASH_POINT", "TargetChanged")
            .env(
                "EMPACK_PUBLICATION_CRASH_OCCURRENCE",
                occurrence.to_string(),
            )
            .env("EMPACK_PUBLICATION_AUTHORING", "1")
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(86));
        let root = ProjectReadRoot::open(project.path()).unwrap();
        let publisher = Publisher::open(&state.path().join("private")).unwrap();
        assert!(publisher.recovery_required(&root).unwrap());
        publisher.recover(&root).unwrap();
        assert!(!publisher.recovery_required(&root).unwrap());
        for (key, bytes) in authoring_documents(true) {
            assert_eq!(
                fs::read(
                    project
                        .path()
                        .join(ProjectLayout::path(&key).unwrap().as_str())
                )
                .unwrap(),
                bytes
            );
        }
        let author = crate::testing::read_authoring(&project.path().join("empack.yml")).unwrap();
        let resolved = DocumentCodec
            .decode_lock(
                &fs::read(project.path().join("empack.lock")).unwrap(),
                &author,
                "recovered",
            )
            .unwrap();
        assert_eq!(resolved.intent().metadata.name, "Updated pack");
    }
}

#[test]
fn corrupted_candidates_and_unknown_journals_block_recovery_without_overwrite() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    assert!(
        publisher
            .publish_with_hook(
                &root,
                prepare(&root),
                &Cancellation::default(),
                &mut |point| {
                    if point == PublicationPoint::IntentDurable {
                        anyhow::bail!("stop before live effects");
                    }
                    Ok(())
                }
            )
            .is_err()
    );
    let state = publisher.project_state(&root).unwrap();
    let journal = load_journal(&state).unwrap().unwrap();
    let retained = state.open_dir_nofollow(&journal.operation).unwrap();
    retained.write("after-1", b"wrong data!").unwrap();
    assert!(publisher.recover(&root).is_err());
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"old intent"
    );
    assert!(!project.path().join("pack").exists());
    let mut corrupt = journal;
    corrupt.schema = 500;
    write_journal(&state, &corrupt).unwrap();
    assert!(publisher.recovery_required(&root).is_err());
    assert!(publisher.recover(&root).is_err());
    state.write("journal.json", b"{ truncated").unwrap();
    assert!(publisher.recover(&root).is_err());
}

#[test]
fn explicit_removal_is_one_file_and_a_busy_project_cannot_publish() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    fs::create_dir(project.path().join("pack")).unwrap();
    fs::write(project.path().join("pack/selected"), b"remove").unwrap();
    fs::write(project.path().join("pack/retained"), b"keep").unwrap();
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let cancel = Cancellation::default();
    let snapshot = root
        .capture(&[path("pack")], SnapshotLimits::default(), &cancel)
        .unwrap();
    let selected = ProjectLayout::classify(&path("pack/selected")).unwrap();
    let observed = observed_files_for(&snapshot, [selected.clone()]).unwrap();
    let plan = plan_files(&observed, &BTreeMap::new(), &BTreeSet::from([selected])).unwrap();
    let mut stage = MutableStage::from_snapshot(&root, &snapshot, &cancel).unwrap();
    stage.remove(&path("pack/selected")).unwrap();
    let proof = VerifiedFileChange::verify(
        snapshot,
        plan,
        stage.freeze(SnapshotLimits::default(), &cancel).unwrap(),
    )
    .unwrap();
    let state = publisher.project_state(&root).unwrap();
    let lease = lock(&state).unwrap();
    assert!(lock(&state).is_err());
    drop(lease);
    publisher.publish(&root, proof, &cancel).unwrap();
    assert!(!project.path().join("pack/selected").exists());
    assert_eq!(
        fs::read(project.path().join("pack/retained")).unwrap(),
        b"keep"
    );
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"old intent"
    );
}

#[test]
fn missing_preview_state_is_not_created() {
    let directory = tempfile::tempdir().unwrap();
    let absent = directory.path().join("state");
    assert!(Publisher::open_existing(&absent).unwrap().is_none());
    assert!(!absent.exists());
}

#[test]
fn unchanged_input_conflicts_are_detected_before_resuming_any_replacement() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    fs::create_dir(project.path().join("pack")).unwrap();
    fs::write(project.path().join("pack/retained"), b"original").unwrap();
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let error = publisher
        .publish_with_hook(
            &root,
            prepare(&root),
            &Cancellation::default(),
            &mut |point| {
                if point == PublicationPoint::IntentDurable {
                    anyhow::bail!("injected crash");
                }
                Ok(())
            },
        )
        .err()
        .unwrap();
    assert!(error.downcast_ref::<RecoveryRequired>().is_some());
    fs::write(project.path().join("pack/retained"), b"useredit").unwrap();
    assert!(publisher.recover(&root).is_err());
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"old intent"
    );
    assert_eq!(
        fs::read(project.path().join("pack/retained")).unwrap(),
        b"useredit"
    );
    assert!(!project.path().join("pack/config/new.txt").exists());
}

#[test]
fn interrupted_restoration_itself_recovers_and_reclamation_preserves_receipt() {
    for point in [
        PublicationPoint::IntentDurable,
        PublicationPoint::SiblingWritten,
        PublicationPoint::SiblingSynced,
        PublicationPoint::TargetChanged,
        PublicationPoint::ProgressDurable,
        PublicationPoint::Verified,
        PublicationPoint::Committed,
    ] {
        let project = tempfile::tempdir().unwrap();
        fixture(project.path());
        let state = tempfile::tempdir().unwrap();
        let publisher = Publisher::open(&state.path().join("private")).unwrap();
        let root = ProjectReadRoot::open(project.path()).unwrap();
        let mut changes = 0;
        assert!(
            publisher
                .publish_with_hook(
                    &root,
                    prepare(&root),
                    &Cancellation::default(),
                    &mut |actual| {
                        if actual == PublicationPoint::TargetChanged {
                            changes += 1;
                            if changes == 2 {
                                anyhow::bail!("crash");
                            }
                        }
                        Ok(())
                    }
                )
                .is_err()
        );
        assert!(publisher.reclaim_committed(&root).is_err());
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "engine::publication::tests::crash_worker",
                "--nocapture",
            ])
            .env("EMPACK_PUBLICATION_CRASH_PROJECT", project.path())
            .env(
                "EMPACK_PUBLICATION_CRASH_STATE",
                state.path().join("private"),
            )
            .env("EMPACK_PUBLICATION_CRASH_POINT", format!("{point:?}"))
            .env("EMPACK_PUBLICATION_CRASH_OCCURRENCE", "1")
            .env("EMPACK_PUBLICATION_RESTORE", "1")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::inherit())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(86), "{point:?}");
        let receipt = publisher.recover(&root).unwrap();
        assert_eq!(receipt.disposition, PublicationDisposition::Restored);
        assert_eq!(publisher.restore_before_images(&root).unwrap(), receipt);
        assert_eq!(
            fs::read(project.path().join("empack.yml")).unwrap(),
            b"old intent"
        );
        assert!(!project.path().join("pack/config/new.txt").exists());
        assert_eq!(
            publisher.reclaim_committed(&root).unwrap(),
            0,
            "settlement already retired its private images"
        );
        assert_eq!(publisher.reclaim_committed(&root).unwrap(), 0);
        assert_eq!(publisher.recover(&root).unwrap(), receipt);
    }
}

#[test]
fn restoration_can_recover_from_a_corrupt_pending_after_image() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    assert!(
        publisher
            .publish_with_hook(
                &root,
                prepare(&root),
                &Cancellation::default(),
                &mut |point| {
                    if point == PublicationPoint::TargetChanged {
                        anyhow::bail!("crash");
                    }
                    Ok(())
                }
            )
            .is_err()
    );
    let state = publisher.project_state(&root).unwrap();
    let journal = load_journal(&state).unwrap().unwrap();
    state
        .open_dir_nofollow(&journal.operation)
        .unwrap()
        .write("after-1", b"bad pending")
        .unwrap();
    assert!(publisher.recover(&root).is_err());
    let receipt = publisher.restore_before_images(&root).unwrap();
    assert_eq!(receipt.disposition, PublicationDisposition::Restored);
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"old intent"
    );
    assert!(!project.path().join("pack/config/new.txt").exists());
}

#[test]
fn restoration_preserves_conflicting_user_edits_and_corrupt_before_images() {
    for external_edit in [false, true] {
        let project = tempfile::tempdir().unwrap();
        fixture(project.path());
        let state = tempfile::tempdir().unwrap();
        let publisher = Publisher::open(&state.path().join("private")).unwrap();
        let root = ProjectReadRoot::open(project.path()).unwrap();
        assert!(
            publisher
                .publish_with_hook(
                    &root,
                    prepare(&root),
                    &Cancellation::default(),
                    &mut |point| {
                        if point == PublicationPoint::TargetChanged {
                            anyhow::bail!("crash");
                        }
                        Ok(())
                    }
                )
                .is_err()
        );
        if external_edit {
            fs::write(project.path().join("empack.yml"), b"useredit!!").unwrap();
        } else {
            let state = publisher.project_state(&root).unwrap();
            let journal = load_journal(&state).unwrap().unwrap();
            state
                .open_dir_nofollow(&journal.operation)
                .unwrap()
                .write("before-0", b"corrupted!")
                .unwrap();
        }
        assert!(publisher.restore_before_images(&root).is_err());
        assert_eq!(
            fs::read(project.path().join("empack.yml")).unwrap(),
            if external_edit {
                b"useredit!!"
            } else {
                b"new intent"
            }
        );
        assert!(publisher.recovery_required(&root).unwrap());
    }
}

#[test]
fn restore_preparation_verifies_needed_before_images_without_creating_scratch() {
    for entered in [false, true] {
        for missing in [false, true] {
            let project = tempfile::tempdir().unwrap();
            fixture(project.path());
            let state = tempfile::tempdir().unwrap();
            let publisher = Publisher::open(&state.path().join("private")).unwrap();
            let root = ProjectReadRoot::open(project.path()).unwrap();
            assert!(
                publisher
                    .publish_with_hook(
                        &root,
                        prepare(&root),
                        &Cancellation::default(),
                        &mut |point| {
                            let stop = if entered {
                                PublicationPoint::TargetChanged
                            } else {
                                PublicationPoint::IntentDurable
                            };
                            if point == stop {
                                anyhow::bail!("Owned interruption");
                            }
                            Ok(())
                        },
                    )
                    .is_err()
            );
            let slot = publisher.project_state(&root).unwrap();
            let journal = load_journal(&slot).unwrap().unwrap();
            let retained = slot.open_dir_nofollow(&journal.operation).unwrap();
            if missing {
                retained.remove_file("before-0").unwrap();
            } else {
                retained.write("before-0", b"corrupted!").unwrap();
            }
            let project_before = crate::test_support::file_bytes(project.path());
            let private_before = crate::test_support::file_bytes(state.path());
            let prepared = publisher.prepare_recovery(&root, RecoveryAction::Restore);
            assert_eq!(
                prepared.is_ok(),
                !entered,
                "Needed invalid image must refuse; no-op must not require it"
            );
            assert_eq!(
                crate::test_support::file_bytes(project.path()),
                project_before
            );
            assert_eq!(
                crate::test_support::file_bytes(state.path()),
                private_before
            );
            assert!(!retained.exists("restore-0"));
            if entered {
                use crate::engine::diagnostics::*;
                let error = prepared.err().unwrap();
                let diagnostic = error.downcast_ref::<Diagnostic>().unwrap();
                let object = diagnostic.object.as_deref().unwrap();
                assert!(
                    object.contains(&journal.operation)
                        && object.contains("before-0")
                        && object.contains("empack.yml")
                );
                assert_eq!(diagnostic.phase, DiagnosticPhase::Verification);
                assert_eq!(diagnostic.recovery, RecoveryClassification::Required);
                assert!(publisher.recovery_required(&root).unwrap());
            } else {
                let receipt = publisher
                    .recover_prepared(&root, prepared.unwrap().unwrap())
                    .unwrap();
                assert_eq!(receipt.changed_files, 0);
                assert_eq!(
                    crate::test_support::file_bytes(project.path()),
                    project_before
                );
                assert!(!publisher.recovery_required(&root).unwrap());
            }
        }
    }
}

#[test]
fn approved_restore_rechecks_a_before_image_changed_after_preview() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    assert!(
        publisher
            .publish_with_hook(
                &root,
                prepare(&root),
                &Cancellation::default(),
                &mut |point| {
                    if point == PublicationPoint::TargetChanged {
                        anyhow::bail!("Owned interruption");
                    }
                    Ok(())
                }
            )
            .is_err()
    );
    let cancelled = Cancellation::default();
    cancelled.cancel();
    let private_before = crate::test_support::file_bytes(state.path());
    let error = publisher
        .prepare_recovery_with_cancel(&root, RecoveryAction::Restore, &cancelled)
        .err()
        .unwrap();
    assert!(error.is::<crate::application::process_runtime::Interrupted>());
    assert_eq!(
        crate::test_support::file_bytes(state.path()),
        private_before
    );
    let prepared = publisher
        .prepare_recovery(&root, RecoveryAction::Restore)
        .unwrap()
        .unwrap();
    let slot = publisher.project_state(&root).unwrap();
    let journal = load_journal(&slot).unwrap().unwrap();
    let journal_before = slot.read("journal.json").unwrap();
    let retained = slot.open_dir_nofollow(&journal.operation).unwrap();
    retained.write("before-0", b"corrupted!").unwrap();
    let project_before = crate::test_support::file_bytes(project.path());
    assert!(publisher.recover_prepared(&root, prepared).is_err());
    assert_eq!(
        crate::test_support::file_bytes(project.path()),
        project_before
    );
    assert_eq!(slot.read("journal.json").unwrap(), journal_before);
    assert!(publisher.recovery_required(&root).unwrap());
}

#[cfg(windows)]
#[test]
fn executable_output_intent_publishes_and_converges_on_windows_without_claiming_native_mode_verification()
 {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let cancel = Cancellation::default();
    let snapshot = root
        .capture(&[path("empack.yml")], SnapshotLimits::default(), &cancel)
        .unwrap();
    let mut output = expected(b"new script");
    output.permissions.executable = true;
    let desired = BTreeMap::from([(ManagedPath::IntentDocument, output)]);
    let observed = observed_files_for(&snapshot, desired.keys().cloned()).unwrap();
    let plan = plan_files(&observed, &desired, &BTreeSet::new()).unwrap();
    let mut stage = MutableStage::empty().unwrap();
    stage
        .write(&path("empack.yml"), &mut &b"new script"[..], 10, &cancel)
        .unwrap();
    let proof = VerifiedFileChange::verify(
        snapshot,
        plan,
        stage.freeze(SnapshotLimits::default(), &cancel).unwrap(),
    )
    .unwrap();
    let receipt = publisher.publish(&root, proof, &cancel).unwrap();
    assert!(!receipt.executable_bits_verified);
    let snapshot = root
        .capture(&[path("empack.yml")], SnapshotLimits::default(), &cancel)
        .unwrap();
    let observed = observed_files_for(&snapshot, desired.keys().cloned()).unwrap();
    let repeated = plan_files(&observed, &desired, &BTreeSet::new()).unwrap();
    assert!(repeated.changes().is_empty());
    assert!(
        repeated.expected()[&ManagedPath::IntentDocument]
            .permissions
            .executable
    );
}

#[test]
fn read_only_coordination_refuses_hot_journals_and_never_creates_state() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let host = tempfile::tempdir().unwrap();
    let path = host.path().join("private");
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let reader = RecoveryReader::new(path.clone());
    drop(reader.enter(&root).unwrap());
    assert!(!path.exists());
    let publisher = Publisher::open(&path).unwrap();
    let result = publisher.publish_with_hook(
        &root,
        prepare(&root),
        &Cancellation::default(),
        &mut |point| {
            if point == PublicationPoint::IntentDurable {
                anyhow::bail!("interrupt fixture");
            }
            Ok(())
        },
    );
    assert!(result.is_err());
    assert!(reader.enter(&root).is_err());
    publisher.recover(&root).unwrap();
    let guard = reader.enter(&root).unwrap();
    let state = publisher.project_state(&root).unwrap();
    assert!(
        lock(&state).is_err(),
        "snapshot read coordination must exclude publication"
    );
    drop(guard);
    assert!(lock(&state).is_ok());
}

#[test]
fn separate_source_and_artifact_budgets_survive_interrupted_publication() {
    use crate::engine::verification::observed_artifacts_for;
    for artifact_limit in [16, 128] {
        let project = tempfile::tempdir().unwrap();
        fs::write(project.path().join("input"), b"input").unwrap();
        fs::create_dir_all(project.path().join("pack/ignored")).unwrap();
        fs::write(project.path().join("pack/.packwizignore"), b"ignored/\n").unwrap();
        fs::write(project.path().join("pack/ignored/huge"), vec![0; 1024]).unwrap();
        let filter =
            crate::engine::source::CaptureFilter::author(&["ignored/".into()], &[]).unwrap();
        let state = tempfile::tempdir().unwrap();
        let publisher = Publisher::open(&state.path().join("private")).unwrap();
        let root = ProjectReadRoot::open(project.path()).unwrap();
        let cancel = Cancellation::default();
        let source_limits = SnapshotLimits {
            file_bytes: 32,
            total_bytes: 32,
            ..SnapshotLimits::default()
        };
        let artifact_limits = SnapshotLimits {
            file_bytes: artifact_limit,
            total_bytes: artifact_limit,
            ..SnapshotLimits::default()
        };
        let base = root
            .capture_filtered(
                &[path("input"), path("pack")],
                source_limits,
                Some(&filter),
                &cancel,
            )
            .unwrap()
            .merge(
                root.capture(&[path("dist/result.zip")], artifact_limits, &cancel)
                    .unwrap(),
            )
            .unwrap();
        let target = ManagedPath::Artifact(path("result.zip"));
        let bytes = vec![0xab; 64];
        let desired = BTreeMap::from([(target.clone(), expected(&bytes))]);
        let plan = plan_files(
            &observed_artifacts_for(&base, [target]).unwrap(),
            &desired,
            &BTreeSet::new(),
        )
        .unwrap();
        let mut stage = MutableStage::empty().unwrap();
        stage
            .write(&path("dist/result.zip"), &mut bytes.as_slice(), 64, &cancel)
            .unwrap();
        let proof = VerifiedFileChange::verify_artifacts(
            base,
            plan,
            stage.freeze(SnapshotLimits::default(), &cancel).unwrap(),
        );
        if artifact_limit == 16 {
            assert!(
                proof.is_err(),
                "source budget must not widen artifact limits"
            );
            assert!(!project.path().join("dist").exists());
            continue;
        }
        assert!(
            publisher
                .publish_with_hook(&root, proof.unwrap(), &cancel, &mut |point| {
                    if point == PublicationPoint::TargetChanged {
                        anyhow::bail!("simulate interruption");
                    }
                    Ok(())
                })
                .is_err()
        );
        assert!(publisher.recovery_required(&root).unwrap());
        fs::write(project.path().join("pack/ignored/huge"), vec![1; 2048]).unwrap();
        fs::write(project.path().join("input"), vec![0; 33]).unwrap();
        assert!(
            publisher.recover(&root).is_err(),
            "artifact budget must not widen source limits"
        );
        fs::write(project.path().join("input"), b"input").unwrap();
        publisher.recover(&root).unwrap();
        assert_eq!(
            fs::read(project.path().join("dist/result.zip")).unwrap(),
            bytes
        );
    }
}

#[test]
fn recovery_plans_are_read_only_and_bind_journal_and_visible_effects() {
    for action in [RecoveryAction::Finish, RecoveryAction::Restore] {
        for point in [
            PublicationPoint::IntentDurable,
            PublicationPoint::TargetChanged,
        ] {
            let project = tempfile::tempdir().unwrap();
            fixture(project.path());
            let state = tempfile::tempdir().unwrap();
            let publisher = Publisher::open(&state.path().join("private")).unwrap();
            let root = ProjectReadRoot::open(project.path()).unwrap();
            assert!(publisher.inspect_recovery(&root).unwrap().is_none());
            assert!(!publisher.host.exists(root_key(&root).unwrap()));
            assert!(
                publisher
                    .publish_with_hook(
                        &root,
                        prepare(&root),
                        &Cancellation::default(),
                        &mut |actual| {
                            if actual == point {
                                anyhow::bail!("interrupted fixture");
                            }
                            Ok(())
                        }
                    )
                    .is_err()
            );
            let before = fs::read(project.path().join("empack.yml")).unwrap();
            let journal_dir = publisher
                .host
                .open_dir_nofollow(root_key(&root).unwrap())
                .unwrap();
            let old_journal = serde_json::to_vec(&load_journal(&journal_dir).unwrap()).unwrap();
            let status = publisher.inspect_recovery(&root).unwrap().unwrap();
            let plan = publisher.prepare_recovery(&root, action).unwrap().unwrap();
            assert_eq!(plan.status(), &status);
            assert_eq!(fs::read(project.path().join("empack.yml")).unwrap(), before);
            assert_eq!(
                serde_json::to_vec(&load_journal(&journal_dir).unwrap()).unwrap(),
                old_journal
            );
            let receipt = publisher.recover_prepared(&root, plan).unwrap();
            assert_eq!(
                receipt.disposition,
                if action == RecoveryAction::Finish {
                    PublicationDisposition::Published
                } else {
                    PublicationDisposition::Restored
                }
            );
            assert_eq!(
                fs::read(project.path().join("empack.yml")).unwrap(),
                if action == RecoveryAction::Finish {
                    b"new intent"
                } else {
                    b"old intent"
                }
            );
            assert!(publisher.inspect_recovery(&root).unwrap().is_none());
        }
    }
}
#[test]
fn approved_recovery_rejects_late_edits_and_journal_progress() {
    for changed_journal in [false, true] {
        let project = tempfile::tempdir().unwrap();
        fixture(project.path());
        let state = tempfile::tempdir().unwrap();
        let publisher = Publisher::open(&state.path().join("private")).unwrap();
        let root = ProjectReadRoot::open(project.path()).unwrap();
        assert!(
            publisher
                .publish_with_hook(
                    &root,
                    prepare(&root),
                    &Cancellation::default(),
                    &mut |point| {
                        if point == PublicationPoint::IntentDurable {
                            anyhow::bail!("interrupted fixture");
                        }
                        Ok(())
                    }
                )
                .is_err()
        );
        let prepared = publisher
            .prepare_recovery(&root, RecoveryAction::Finish)
            .unwrap()
            .unwrap();
        if changed_journal {
            publisher.recover(&root).unwrap();
        } else {
            fs::write(project.path().join("empack.yml"), b"user edit!").unwrap();
        }
        assert!(publisher.recover_prepared(&root, prepared).is_err());
        assert_eq!(
            fs::read(project.path().join("empack.yml")).unwrap(),
            if changed_journal {
                b"new intent"
            } else {
                b"user edit!"
            }
        );
    }
}

pub(in crate::engine) fn interrupted_fixture(project: &Path, state: &Path) -> RecoveryStatus {
    fixture(project);
    let publisher = Publisher::open(state).unwrap();
    let root = ProjectReadRoot::open(project).unwrap();
    assert!(
        publisher
            .publish_with_hook(
                &root,
                prepare(&root),
                &Cancellation::default(),
                &mut |point| {
                    if point == PublicationPoint::TargetChanged {
                        anyhow::bail!("interrupted fixture");
                    }
                    Ok(())
                }
            )
            .is_err()
    );
    publisher.inspect_recovery(&root).unwrap().unwrap()
}

#[test]
fn recovery_preview_preserves_journal_siblings_until_approved_execution() {
    for action in [RecoveryAction::Finish, RecoveryAction::Restore] {
        for occurrence in [1, 2] {
            let project = tempfile::tempdir().unwrap();
            fixture(project.path());
            let state = tempfile::tempdir().unwrap();
            let publisher = Publisher::open(&state.path().join("private")).unwrap();
            let root = ProjectReadRoot::open(project.path()).unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "engine::publication::tests::crash_worker",
                    "--nocapture",
                ])
                .env("EMPACK_PUBLICATION_CRASH_PROJECT", project.path())
                .env(
                    "EMPACK_PUBLICATION_CRASH_STATE",
                    state.path().join("private"),
                )
                .env("EMPACK_PUBLICATION_CRASH_POINT", "SiblingWritten")
                .env(
                    "EMPACK_PUBLICATION_CRASH_OCCURRENCE",
                    occurrence.to_string(),
                )
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::inherit())
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(86));
            let directory = publisher
                .host
                .open_dir_nofollow(root_key(&root).unwrap())
                .unwrap();
            let journal = load_journal(&directory).unwrap().unwrap();
            let siblings: Vec<_> = journal
                .changes
                .iter()
                .filter_map(|change| {
                    let path = project
                        .path()
                        .join(&change.target)
                        .parent()
                        .unwrap()
                        .join(change.sibling.as_ref()?);
                    path.is_file().then(|| {
                        let bytes = fs::read(&path).unwrap();
                        let modified = fs::metadata(&path).unwrap().modified().unwrap();
                        (path, bytes, modified)
                    })
                })
                .collect();
            assert_eq!(siblings.len(), 1);
            // Only exact journal scratch is excluded; unrelated additions still conflict.
            let unrelated = project.path().join("pack/unrelated.txt");
            fs::create_dir_all(unrelated.parent().unwrap()).unwrap();
            fs::write(&unrelated, b"user content").unwrap();
            assert!(publisher.prepare_recovery(&root, action).is_err());
            assert!(siblings[0].0.exists());
            fs::remove_file(unrelated).unwrap();
            let planned = publisher.prepare_recovery(&root, action).unwrap().unwrap();
            for (path, bytes, modified) in &siblings {
                assert!(path.exists(), "preview removed journal sibling");
                assert_eq!(&fs::read(path).unwrap(), bytes);
                assert_eq!(&fs::metadata(path).unwrap().modified().unwrap(), modified);
            }
            publisher.recover_prepared(&root, planned).unwrap();
            for (path, _, _) in siblings {
                assert!(!path.exists());
            }
        }
    }
}

pub(crate) fn interrupt_publication(
    publisher: &Publisher,
    root: &ProjectReadRoot,
    verified: VerifiedFileChange,
    point: PublicationPoint,
) -> Result<PublicationReceipt> {
    publisher.publish_with_hook(root, verified, &Cancellation::default(), &mut |actual| {
        if actual == point {
            anyhow::bail!("injected publication interruption");
        }
        Ok(())
    })
}

pub(crate) fn crash_publication(
    publisher: &Publisher,
    root: &ProjectReadRoot,
    verified: VerifiedFileChange,
    point: PublicationPoint,
) -> Result<PublicationReceipt> {
    publisher.publish_with_hook(root, verified, &Cancellation::default(), &mut |actual| {
        if actual == point {
            std::process::exit(86);
        }
        Ok(())
    })
}

#[test]
fn concurrent_private_directory_openers_share_one_verified_boundary() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("state");
    let start = std::sync::Barrier::new(8);
    let identities = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    let directory = open_private_directory(&path, true).unwrap();
                    native::directory_identity(&directory).unwrap()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert!(identities.iter().all(|identity| *identity == identities[0]));
}

#[test]
fn repeated_publications_reclaim_previous_copies_and_preserve_unknown_neighbors() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let directory = publisher.project_state(&root).unwrap();
    directory.create_dir("op-unknown").unwrap();
    directory.write("op-unknown/keep", b"unowned").unwrap();
    let mut previous = None;
    for _ in 0..8 {
        fs::write(project.path().join("empack.yml"), b"old intent").unwrap();
        let receipt = publisher
            .publish(&root, prepare(&root), &Cancellation::default())
            .unwrap();
        if let Some(previous) = previous {
            assert!(
                !directory.exists(previous),
                "previous recovery copies leaked"
            );
        }
        previous = Some(receipt.operation);
        let observed = crate::engine::retained_cleanup::budget::inspect(
            &publisher.host,
            Default::default(),
            &Cancellation::default(),
        )
        .unwrap()
        .total()
        .unwrap();
        assert!(
            observed.bytes < 16 << 10,
            "settled staging bytes grew across repeated publications"
        );
        assert!(
            observed.objects <= 16,
            "settled operation namespaces accumulated"
        );
    }
    publisher.reclaim_committed(&root).unwrap();
    assert!(!directory.exists(previous.unwrap()));
    assert_eq!(directory.read("op-unknown/keep").unwrap(), b"unowned");
}

#[test]
fn private_state_capacity_owner_refuses_publication_before_project_effects() {
    use crate::engine::retained_cleanup::budget::{Budget, Charge, Purpose};
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let path = state.path().join("private");
    let publisher = Publisher::open(&path).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let budget = Budget::acquire(&path, Default::default()).unwrap();
    let reservation = budget
        .reserve(
            Purpose::SavedBuild,
            "other-live-write".into(),
            Charge {
                bytes: 4096,
                objects: 4,
            },
            1,
            &Cancellation::default(),
        )
        .unwrap();
    let source_before = crate::test_support::file_bytes(project.path());
    let retained_before = crate::test_support::file_bytes(state.path());
    let error = publisher
        .publish(&root, prepare(&root), &Cancellation::default())
        .unwrap_err();
    assert!(format!("{error:#}").contains("Private-state storage is busy"));
    assert_eq!(
        crate::test_support::file_bytes(project.path()),
        source_before
    );
    assert_eq!(
        crate::test_support::file_bytes(state.path()),
        retained_before
    );
    reservation.finish().unwrap();
    drop(budget);
    let receipt = publisher
        .publish(&root, prepare(&root), &Cancellation::default())
        .unwrap();
    assert!(receipt.storage_accounting_pending.is_none());
    assert!(!path.join("retention-budget-v1/reservation.json").exists());
}

#[cfg(unix)]
#[test]
fn replaced_private_state_path_cannot_receive_another_roots_budget_record() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let scratch = tempfile::tempdir().unwrap();
    let selected = scratch.path().join("private");
    let publisher = Publisher::open(&selected).unwrap();
    fs::rename(&selected, scratch.path().join("original-private")).unwrap();
    let foreign = Publisher::open(&selected).unwrap();
    foreign.host.write("owner-note", b"foreign state").unwrap();
    let before = crate::test_support::file_bytes(scratch.path());
    let source = crate::test_support::file_bytes(project.path());
    let root = ProjectReadRoot::open(project.path()).unwrap();
    assert!(
        publisher
            .publish(&root, prepare(&root), &Cancellation::default())
            .is_err()
    );
    assert_eq!(crate::test_support::file_bytes(scratch.path()), before);
    assert_eq!(crate::test_support::file_bytes(project.path()), source);
}

#[test]
fn unexpected_retained_object_blocks_superseding_its_descriptor() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let publisher = Publisher::open(&state.path().join("private")).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    let receipt = publisher
        .publish(&root, prepare(&root), &Cancellation::default())
        .unwrap();
    let directory = publisher.project_state(&root).unwrap();
    let unknown = format!("{}/unowned", receipt.operation);
    directory.write(&unknown, b"keep").unwrap();
    fs::write(project.path().join("empack.yml"), b"old intent").unwrap();
    assert!(
        publisher
            .publish(&root, prepare(&root), &Cancellation::default())
            .is_err()
    );
    assert_eq!(directory.read(&unknown).unwrap(), b"keep");
    assert_eq!(
        load_journal(&directory).unwrap().unwrap().operation,
        receipt.operation
    );
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"old intent"
    );
    directory.remove_file(unknown).unwrap();
    publisher
        .publish(&root, prepare(&root), &Cancellation::default())
        .unwrap();
}

#[test]
fn runtime_crash_worker() {
    let Some(project) = std::env::var_os("EMPACK_RUNTIME_CRASH_PROJECT") else {
        return;
    };
    let state = std::env::var_os("EMPACK_RUNTIME_CRASH_STATE").unwrap();
    let root = ProjectReadRoot::open(Path::new(&project)).unwrap();
    let publisher = Publisher::open(Path::new(&state)).unwrap();
    let mut lease = publisher.lease_instance(&root).unwrap();
    lease.begin().unwrap();
    std::process::exit(87);
}

#[test]
fn abrupt_runtime_owner_exit_blocks_publication_until_exact_acknowledgment() {
    let project = tempfile::tempdir().unwrap();
    fixture(project.path());
    let state = tempfile::tempdir().unwrap();
    let selected = state.path().join("private");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "engine::publication::tests::runtime_crash_worker",
            "--nocapture",
        ])
        .env("EMPACK_RUNTIME_CRASH_PROJECT", project.path())
        .env("EMPACK_RUNTIME_CRASH_STATE", &selected)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(87));
    let publisher = Publisher::open(&selected).unwrap();
    let root = ProjectReadRoot::open(project.path()).unwrap();
    assert!(
        publisher
            .publish(&root, prepare(&root), &Cancellation::default())
            .is_err()
    );
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"old intent"
    );
    let pending = publisher.observe_runtime(&root).unwrap().unwrap();
    let stale = publisher.observe_runtime(&root).unwrap().unwrap();
    publisher.acknowledge_stopped(&root, pending).unwrap();
    let mut running = publisher.lease_instance(&root).unwrap();
    running.begin().unwrap();
    assert!(
        publisher
            .acknowledge_stopped(&root, publisher.observe_runtime(&root).unwrap().unwrap())
            .is_err()
    );
    drop(running); // Simulate unconfirmed retirement; Drop must retain evidence.
    assert!(publisher.acknowledge_stopped(&root, stale).is_err());
    let pending = publisher.observe_runtime(&root).unwrap().unwrap();
    let neighbor = selected.join(root_key(&root).unwrap()).join("unowned-note");
    fs::write(&neighbor, b"keep").unwrap();
    publisher.acknowledge_stopped(&root, pending).unwrap();
    publisher
        .publish(&root, prepare(&root), &Cancellation::default())
        .unwrap();
    assert_eq!(
        fs::read(project.path().join("empack.yml")).unwrap(),
        b"new intent"
    );
    assert_eq!(fs::read(&neighbor).unwrap(), b"keep");
}

mod identity;

mod root_state;
