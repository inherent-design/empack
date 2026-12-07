use super::*;
use std::fs;

fn fixture() -> (tempfile::TempDir, std::path::PathBuf, Budget) {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("operations");
    let budget = Budget::acquire(&path, Limits::default()).unwrap();
    (scratch, path, budget)
}
fn reserve(budget: &Budget) -> Reservation {
    budget
        .reserve(
            Purpose::Publication,
            "test-operation".into(),
            Charge {
                bytes: 128,
                objects: 4,
            },
            1,
            &Cancellation::default(),
        )
        .unwrap()
}

#[test]
fn a_worker_keeps_native_ownership_after_its_observer_drops() {
    let (_scratch, path, budget) = fixture();
    let reservation = reserve(&budget);
    let hold = reservation.hold();
    let (release, waiting) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _physical_owner = hold;
        waiting.recv().unwrap();
    });
    drop(reservation);
    drop(budget);
    assert!(Budget::acquire(&path, Limits::default()).is_err());
    release.send(()).unwrap();
    worker.join().unwrap();
    let reopened = Budget::acquire(&path, Limits::default()).unwrap();
    assert!(reopened.inner.read_claim().unwrap().is_some());
    assert!(
        reopened
            .reconcile_retired(&Cancellation::default())
            .unwrap()
            .is_some()
    );
}

#[test]
fn finishing_before_worker_retirement_preserves_the_claim() {
    let (_scratch, _path, budget) = fixture();
    let reservation = reserve(&budget);
    let hold = reservation.hold();
    assert!(reservation.finish().is_err());
    assert!(budget.reconcile_retired(&Cancellation::default()).is_err());
    drop(hold);
    assert!(
        budget
            .reconcile_retired(&Cancellation::default())
            .unwrap()
            .is_some()
    );
}

#[test]
fn interrupted_writes_remain_charged_after_restart_reconciliation() {
    let (_scratch, path, budget) = fixture();
    let reservation = reserve(&budget);
    fs::create_dir(path.join("project-a")).unwrap();
    fs::write(path.join("project-a/after-0"), b"retained partial write").unwrap();
    drop(reservation);
    assert!(
        budget
            .reserve(
                Purpose::Publication,
                "second".into(),
                Charge::default(),
                0,
                &Cancellation::default()
            )
            .is_err()
    );
    drop(budget);
    let reopened = Budget::acquire(&path, Limits::default()).unwrap();
    let report = reopened
        .reconcile_retired(&Cancellation::default())
        .unwrap()
        .unwrap();
    assert!(report.observed.bytes >= 22);
    assert_eq!(report.reservation_removal, Removal::Observed);
    assert_eq!(
        fs::read(path.join("project-a/after-0")).unwrap(),
        b"retained partial write"
    );
    assert!(
        reopened
            .reconcile_retired(&Cancellation::default())
            .unwrap()
            .is_none()
    );
    reserve(&reopened).finish().unwrap();
}

#[test]
fn finite_capacity_refuses_before_creating_a_payload_or_claim() {
    let (_scratch, path, budget) = fixture();
    assert!(
        budget
            .reserve(
                Purpose::SavedBuild,
                "too-large".into(),
                Charge {
                    bytes: u64::MAX,
                    objects: 1
                },
                1,
                &Cancellation::default()
            )
            .is_err()
    );
    assert!(!path.join(CONTROL).join(RECORD).exists());
    assert_eq!(fs::read_dir(&path).unwrap().count(), 1);
    let reservation = reserve(&budget);
    assert!(
        budget
            .reserve(
                Purpose::SavedBuild,
                "double".into(),
                Charge::default(),
                0,
                &Cancellation::default()
            )
            .is_err()
    );
    reservation.finish().unwrap();
}

#[test]
fn changed_claim_identity_is_not_released_even_when_bytes_match() {
    let (_scratch, path, budget) = fixture();
    let reservation = reserve(&budget);
    let record = path.join(CONTROL).join(RECORD);
    // Keep the old inode live so replacement cannot coincidentally reuse it.
    let old = fs::File::open(&record).unwrap();
    let bytes = fs::read(&record).unwrap();
    fs::remove_file(&record).unwrap();
    fs::write(&record, &bytes).unwrap();
    assert!(reservation.finish().is_err());
    assert_eq!(fs::read(&record).unwrap(), bytes);
    drop(old);
}

#[test]
fn corrupt_or_foreign_claims_are_not_reconciled_as_empty_storage() {
    for bytes in [b"not-json".as_slice(), br#"{"schema":99}"#.as_slice()] {
        let (_scratch, path, budget) = fixture();
        fs::write(path.join(CONTROL).join(RECORD), bytes).unwrap();
        assert!(budget.reconcile_retired(&Cancellation::default()).is_err());
        assert!(
            budget
                .reserve(
                    Purpose::Publication,
                    "new".into(),
                    Charge::default(),
                    0,
                    &Cancellation::default()
                )
                .is_err()
        );
        assert_eq!(fs::read(path.join(CONTROL).join(RECORD)).unwrap(), bytes);
    }
    let (_scratch, path, budget) = fixture();
    drop(reserve(&budget));
    let (mut claim, _) = budget.inner.read_claim().unwrap().unwrap();
    claim.root = [0; 32];
    write_record(&budget.inner.control, RECORD, &claim).unwrap();
    assert!(budget.reconcile_retired(&Cancellation::default()).is_err());
    assert!(path.join(CONTROL).join(RECORD).exists());
}

#[test]
fn older_capacity_claim_without_optional_space_observations_remains_reconcilable() {
    let (_scratch, path, budget) = fixture();
    drop(reserve(&budget));
    fs::write(path.join("held-payload"), b"keep retained bytes").unwrap();
    let (claim, _) = budget.inner.read_claim().unwrap().unwrap();
    let mut value = serde_json::to_value(&claim).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .remove("total_space_observed");
    value.as_object_mut().unwrap().remove("free_margin_bytes");
    write_record(&budget.inner.control, RECORD, &value).unwrap();
    let (older, _) = budget.inner.read_claim().unwrap().unwrap();
    assert!(older.total_space_observed.is_none());
    assert!(older.free_margin_bytes.is_none());
    assert!(
        budget
            .reconcile_retired(&Cancellation::default())
            .unwrap()
            .is_some()
    );
    assert_eq!(
        fs::read(path.join("held-payload")).unwrap(),
        b"keep retained bytes"
    );
}

#[test]
fn corrupt_prior_receipt_prevents_release_and_unknown_neighbors_are_preserved() {
    {
        let (_scratch, path, budget) = fixture();
        drop(reserve(&budget));
        fs::write(
            path.join(CONTROL).join("previous-reconcile.json"),
            b"foreign prior evidence",
        )
        .unwrap();
        let before = crate::test_support::file_bytes(&path);
        assert!(budget.reconcile_retired(&Cancellation::default()).is_err());
        assert_eq!(crate::test_support::file_bytes(&path), before);
    }
    let (_scratch, path, budget) = fixture();
    drop(reserve(&budget));
    fs::write(path.join(CONTROL).join("last-reconcile.json"), b"corrupt").unwrap();
    assert!(budget.reconcile_retired(&Cancellation::default()).is_err());
    assert!(path.join(CONTROL).join(RECORD).exists());
    drop(budget);
    fs::write(path.join(CONTROL).join("foreign-reservation"), b"keep").unwrap();
    let reopened = Budget::acquire(&path, Limits::default()).unwrap();
    assert!(
        reopened
            .reconcile_retired(&Cancellation::default())
            .is_err()
    );
    assert_eq!(
        fs::read(path.join(CONTROL).join("foreign-reservation")).unwrap(),
        b"keep"
    );
}

#[test]
fn exceeded_peak_cannot_be_reported_as_successful_release() {
    let (_scratch, path, budget) = fixture();
    let reservation = reserve(&budget);
    fs::write(
        path.join("oversized"),
        vec![0; (METADATA_BYTES + 4096) as usize],
    )
    .unwrap();
    assert!(reservation.finish().is_err());
    assert!(path.join(CONTROL).join(RECORD).exists());
    // Reconciliation discharges unused future allowance only. It preserves and
    // reports even an overrun, never erases payloads to make the numbers fit.
    let report = budget
        .reconcile_retired(&Cancellation::default())
        .unwrap()
        .unwrap();
    assert!(report.observed.bytes > report.previous_ceiling.bytes);
    assert!(path.join("oversized").exists());
}

#[test]
fn retained_content_backing_keeps_capacity_until_its_last_worker_handle_closes() {
    use crate::engine::content::store::{ContentStoreLimits, FileContentStore};
    let (_scratch, path, budget) = fixture();
    let reservation = budget
        .reserve(
            Purpose::SavedBuild,
            "saved-worker".into(),
            Charge {
                bytes: 128,
                objects: 4,
            },
            1,
            &Cancellation::default(),
        )
        .unwrap();
    let store = FileContentStore::open_retaining(
        &path.join("pending-content"),
        ContentStoreLimits::default(),
        reservation.hold(),
    )
    .unwrap();
    let worker_backing = store.clone();
    drop(store);
    drop(reservation);
    drop(budget);
    assert!(Budget::acquire(&path, Limits::default()).is_err());
    drop(worker_backing);
    let reopened = Budget::acquire(&path, Limits::default()).unwrap();
    let report = reopened
        .reconcile_retired(&Cancellation::default())
        .unwrap()
        .unwrap();
    assert!(report.observed.objects >= 5);
    assert!(path.join("pending-content/store.lock").exists());
}

#[test]
fn retained_capacity_is_bound_to_its_actual_write_purpose() {
    let (_scratch, _path, budget) = fixture();
    let reservation = reserve(&budget);
    let hold = reservation.hold();
    assert!(hold.check_purpose(Purpose::Publication).is_ok());
    assert!(hold.check_purpose(Purpose::RootAssociation).is_ok());
    assert!(hold.check_purpose(Purpose::Creation).is_err());
    assert!(hold.check_content_retention().is_err());
    drop(hold);
    reservation.finish().unwrap();
    let saved = budget
        .reserve(
            Purpose::SavedBuild,
            "saved".into(),
            Charge::default(),
            0,
            &Cancellation::default(),
        )
        .unwrap();
    let hold = saved.hold();
    assert!(hold.check_content_retention().is_ok());
    assert!(hold.check_purpose(Purpose::RootAssociation).is_ok());
    assert!(hold.check_purpose(Purpose::Publication).is_err());
    drop(hold);
    saved.finish().unwrap();
}

#[test]
fn pre_admission_temporary_files_remain_charged_without_locking_out_new_work() {
    use std::io::Write;
    let (_scratch, path, budget) = fixture();
    // Authored interrupted-write state, not a claim that a process was killed
    // inside write_record. No worker could have begun before canonical admission.
    let (name, mut temporary) =
        crate::engine::staging::create_temporary(&budget.inner.control).unwrap();
    temporary
        .write_all(b"partial reservation metadata")
        .unwrap();
    temporary.sync_all().unwrap();
    let identity = native::identity(&temporary).unwrap();
    drop(temporary);
    drop(budget);
    let reopened = Budget::acquire(&path, Limits::default()).unwrap();
    let claim = reserve(&reopened);
    let observed = inspect(
        &reopened.inner.root,
        Limits::default(),
        &Cancellation::default(),
    )
    .unwrap()
    .total()
    .unwrap();
    assert!(observed.bytes >= 28);
    claim.finish().unwrap();
    assert_eq!(
        fs::read(path.join(CONTROL).join(&name)).unwrap(),
        b"partial reservation metadata"
    );
    assert_eq!(
        native::identity(&native::open_file(&reopened.inner.control, &name).unwrap()).unwrap(),
        identity
    );
}

#[test]
fn budget_control_crash_worker() {
    let Some(root) = std::env::var_os("EMPACK_TEST_BUDGET_CONTROL_ROOT") else {
        return;
    };
    let budget = Budget::acquire(Path::new(&root), Limits::default()).unwrap();
    let reservation = reserve(&budget);
    fs::write(
        Path::new(&root).join("held-payload"),
        b"keep actual stored charge",
    )
    .unwrap();
    if std::env::var("EMPACK_TEST_BUDGET_CONTROL_POINT").unwrap() == "payload:stored" {
        control_point("payload", "stored");
    }
    drop(reservation);
    budget.reconcile_retired(&Cancellation::default()).unwrap();
    panic!("Selected accounting fail-stop point did not execute");
}

#[test]
fn actual_control_record_process_exits_preserve_charges_and_allow_restart() {
    for point in [
        "reservation.json:allocated",
        "reservation.json:written",
        "reservation.json:synced",
        "reservation.json:published",
        "payload:stored",
        "last-reconcile.json:published",
        "reservation.json:removed",
    ] {
        let scratch = tempfile::tempdir().unwrap();
        let root = scratch.path().join("operations");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "engine::retained_cleanup::budget::lease::tests::budget_control_crash_worker",
                "--nocapture",
            ])
            .env("EMPACK_TEST_BUDGET_CONTROL_ROOT", &root)
            .env("EMPACK_TEST_BUDGET_CONTROL_POINT", point)
            .status()
            .unwrap();
        assert_eq!(
            status.code(),
            Some(86),
            "{point} did not reach its actual fail-stop point"
        );
        let retained = crate::test_support::file_bytes(&root);
        let reopened = Budget::acquire(&root, Limits::default()).unwrap();
        reopened
            .reconcile_retired(&Cancellation::default())
            .unwrap();
        let next = reserve(&reopened);
        next.finish().unwrap();
        // Preserve every payload and noncanonical partial control file. Only
        // canonical accounting metadata can be replaced/retired by this protocol.
        for (path, bytes) in retained {
            if path == std::path::Path::new("held-payload")
                || path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with(".empack-candidate-"))
            {
                assert_eq!(
                    fs::read(root.join(&path)).unwrap(),
                    bytes,
                    "{point}: {path:?}"
                );
            }
        }
        assert!(!root.join(CONTROL).join(RECORD).exists());
    }
}
