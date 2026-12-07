use super::*;
use std::time::Duration;
fn request() -> ResourceRequest {
    ResourceRequest {
        jobs: 1,
        memory_bytes: 8,
        scratch_bytes: 4,
        open_files: 1,
    }
}
fn retained() -> ResourceRequest {
    ResourceRequest {
        jobs: 0,
        ..request()
    }
}
fn runtime<T: Send + Sync + 'static>() -> (OperationRuntime<T>, ResourceGovernor) {
    let governor = ResourceGovernor::new(request());
    (OperationRuntime::new(governor.clone(), 4), governor)
}
#[tokio::test]
async fn driver_returned_value_survives_worker_retirement_failure() {
    let (runtime, governor) = runtime::<Arc<u8>>();
    let value = Arc::new(7);
    let retained = Arc::downgrade(&value);
    let mut handle = runtime
        .start(move |scope| async move {
            drop(
                scope.spawn(request(), ResourceRequest::default(), |_| async {
                    panic!("retirement fixture");
                })?,
            );
            Ok(value)
        })
        .unwrap();
    assert!(matches!(
        &*handle.wait().await,
        OperationOutcome::Failed(RuntimeError::Panicked)
    ));
    assert_eq!(governor.status().reserved, ResourceRequest::default());
    assert_eq!(retained.upgrade().as_deref(), Some(&7));
    let details = handle.terminal_details().unwrap();
    assert!(matches!(&**details.driver(), OperationOutcome::Completed(value) if **value == 7));
    assert_eq!(details.retirement_failures(), &[RuntimeError::Panicked]);
    assert!(runtime.release_completed(handle.id()));
    assert_eq!(retained.upgrade().as_deref(), Some(&7));
    drop(handle);
    assert_eq!(retained.upgrade().as_deref(), Some(&7));
    drop(details);
    assert!(retained.upgrade().is_none());
}
#[tokio::test]
async fn terminal_details_preserve_driver_priority_and_all_worker_faults() {
    for driver in ["value", "cancelled", "panic"] {
        let governor = ResourceGovernor::new(ResourceRequest {
            jobs: 2,
            ..Default::default()
        });
        let runtime = OperationRuntime::new(governor.clone(), 1);
        let mut handle = runtime
            .start(move |scope| async move {
                for _ in 0..2 {
                    drop(scope.spawn(
                        ResourceRequest {
                            jobs: 1,
                            ..Default::default()
                        },
                        ResourceRequest::default(),
                        |_| async {
                            panic!("independent worker fault");
                        },
                    )?);
                }
                match driver {
                    "value" => Ok(9),
                    "cancelled" => Err(RuntimeError::Cancelled),
                    _ => panic!("independent driver fault"),
                }
            })
            .unwrap();
        assert!(handle.terminal_details().is_none());
        let headline = handle.wait().await;
        let details = handle.terminal_details().unwrap();
        assert_eq!(
            details.retirement_failures(),
            &[RuntimeError::Panicked, RuntimeError::Panicked]
        );
        let mut diagnostic = crate::engine::diagnostics::Diagnostic::new(
            crate::engine::diagnostics::DiagnosticCode::OperationFailed,
            crate::engine::diagnostics::DiagnosticPhase::Execution,
        );
        diagnostic.retain_runtime_failures(&details);
        let wire = serde_json::to_value(&diagnostic).unwrap();
        assert_eq!(
            wire["runtime_failures"].as_array().unwrap().len(),
            if driver == "value" { 2 } else { 3 }
        );
        if driver == "cancelled" {
            assert_eq!(
                wire["runtime_failures"][0],
                serde_json::json!({"phase":"driver","code":"cancelled"})
            );
        }
        assert!(!wire.to_string().contains("independent worker fault"));
        match driver {
            "value" => assert!(matches!(
                &**details.driver(),
                OperationOutcome::Completed(9)
            )),
            "cancelled" => assert!(matches!(
                &**details.driver(),
                OperationOutcome::Failed(RuntimeError::Cancelled)
            )),
            _ => assert!(matches!(
                &**details.driver(),
                OperationOutcome::Failed(RuntimeError::Panicked)
            )),
        }
        assert!(
            matches!(&*headline, OperationOutcome::Failed(error) if *error == if driver == "cancelled" { RuntimeError::Cancelled } else { RuntimeError::Panicked })
        );
        assert_eq!(governor.status().reserved, ResourceRequest::default());
        let mut observer = runtime.observe(handle.id()).unwrap();
        assert!(Arc::ptr_eq(&headline, &observer.wait().await));
        assert!(Arc::ptr_eq(&details, &observer.terminal_details().unwrap()));
        assert!(runtime.release_completed(handle.id()));
        assert!(Arc::ptr_eq(&details, &observer.terminal_details().unwrap()));
    }
}
#[tokio::test]
async fn explicit_retirement_fault_cannot_be_forgotten_by_the_supervisor() {
    let (runtime, governor) = runtime::<u8>();
    let mut handle = runtime
        .start(|scope| async move {
            drop(
                scope.spawn(request(), ResourceRequest::default(), |_| async {
                    panic!("explicit retirement fault")
                })?,
            );
            assert_eq!(scope.retire().await, Err(RuntimeError::Panicked));
            Ok(9)
        })
        .unwrap();
    assert!(matches!(
        &*handle.wait().await,
        OperationOutcome::Failed(RuntimeError::Panicked)
    ));
    let details = handle.terminal_details().unwrap();
    assert!(matches!(
        &**details.driver(),
        OperationOutcome::Completed(9)
    ));
    assert_eq!(details.retirement_failures(), &[RuntimeError::Panicked]);
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}
#[tokio::test]
async fn failed_headline_keeps_returned_output_charged_until_its_last_reader_releases_it() {
    let request = ResourceRequest {
        jobs: 1,
        memory_bytes: 8,
        ..Default::default()
    };
    let retained = ResourceRequest {
        memory_bytes: 8,
        ..Default::default()
    };
    let governor = ResourceGovernor::new(request);
    let runtime = OperationRuntime::new(governor.clone(), 1);
    let mut handle = runtime
        .start(move |mut scope| async move {
            let worker = scope.spawn(request, retained, |_| async { 7u8 })?;
            let value = scope.accept(worker.wait().await?)?;
            drop(scope.spawn(
                ResourceRequest {
                    jobs: 1,
                    ..Default::default()
                },
                ResourceRequest::default(),
                |_| async { panic!("later worker fault") },
            )?);
            Ok(value)
        })
        .unwrap();
    assert!(matches!(
        &*handle.wait().await,
        OperationOutcome::Failed(RuntimeError::Panicked)
    ));
    let details = handle.terminal_details().unwrap();
    assert!(matches!(&**details.driver(), OperationOutcome::Completed(value) if **value == 7));
    assert_eq!(governor.status().reserved, retained);
    assert!(runtime.release_completed(handle.id()));
    drop(handle);
    assert_eq!(governor.status().reserved, retained);
    drop(details);
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}
#[tokio::test]
async fn escaped_progress_reporters_cannot_present_work_after_terminal_completion() {
    let (runtime, governor) = runtime::<u8>();
    let (send_reporter, reporter) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let mut owner = runtime
        .start(move |scope| async move {
            scope.report_progress(WorkProgress::SavingCachedContent);
            send_reporter.send(scope.progress_reporter()).ok().unwrap();
            released.await.unwrap();
            Ok(5)
        })
        .unwrap();
    let reporter = reporter.await.unwrap();
    let mut observer = runtime.observe(owner.id()).unwrap();
    assert_eq!(owner.progress(), Some(WorkProgress::SavingCachedContent));
    reporter(WorkProgress::PublishingChanges);
    assert_eq!(observer.progress(), Some(WorkProgress::PublishingChanges));
    release.send(()).unwrap();
    let outcome = owner.wait().await;
    assert!(matches!(&*outcome, OperationOutcome::Completed(5)));
    assert_eq!(owner.progress(), None);
    reporter(WorkProgress::RevalidatingInputs);
    assert_eq!(observer.progress(), None);
    assert!(Arc::ptr_eq(&outcome, &observer.wait().await));
    assert!(runtime.release_completed(owner.id()));
    reporter(WorkProgress::CheckingConflicts);
    assert_eq!(observer.progress(), None);
    assert!(Arc::ptr_eq(&outcome, &observer.wait().await));
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}
#[tokio::test]
async fn missed_notifications_retain_terminal_results_and_explicit_eviction() {
    let (runtime, _) = runtime::<u8>();
    let mut first = runtime.start(|_| async { Ok(42) }).unwrap();
    let id = first.id();
    let outcome = first.wait().await;
    assert!(matches!(&*outcome, OperationOutcome::Completed(42)));
    drop(first);
    let mut observer = runtime.observe(id).unwrap();
    assert!(Arc::ptr_eq(&outcome, &observer.wait().await));
    assert!(runtime.release_completed(id));
    assert!(runtime.observe(id).is_none());
    assert!(matches!(
        &*observer.wait().await,
        OperationOutcome::Completed(42)
    ));
    runtime.shutdown().await;
    assert!(matches!(
        runtime.start(|_| async { Ok(1) }),
        Err(RuntimeError::Closed)
    ));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropped_handle_cannot_release_running_blocking_work_or_skip_retirement() {
    use std::io::{Read, Seek, Write};

    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("owned-worker-output");
    let worker_path = path.clone();
    let governor = ResourceGovernor::new(request());
    let runtime = OperationRuntime::new(governor.clone(), 1);
    let (release, wait) = std::sync::mpsc::channel();
    let (started, ready) = oneshot::channel();
    let handle = runtime
        .start(move |scope| async move {
            let worker =
                scope.spawn_blocking(request(), ResourceRequest::default(), move |cancel| {
                    let mut file = std::fs::OpenOptions::new()
                        .create_new(true)
                        .read(true)
                        .write(true)
                        .open(worker_path)
                        .unwrap();
                    file.write_all(b"data").unwrap();
                    file.sync_all().unwrap();
                    let _ = started.send(cancel);
                    // Disconnect also releases the worker if an assertion panics.
                    match wait.recv_timeout(Duration::from_secs(10)) {
                        Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            panic!("file owner was not released before the fixture deadline")
                        }
                    }
                    file.rewind().unwrap();
                    let mut bytes = Vec::new();
                    file.read_to_end(&mut bytes).unwrap();
                    assert_eq!(bytes, b"data");
                    drop(file);
                })?;
            scope.cancellation().cancelled().await;
            drop(worker); // Losing the receiver cannot detach the file owner.
            Err::<(), _>(RuntimeError::Cancelled)
        })
        .unwrap();
    let id = handle.id();
    let mut observer = runtime.observe(id).unwrap();
    let worker_cancel = tokio::time::timeout(Duration::from_secs(10), ready)
        .await
        .unwrap()
        .unwrap();
    assert!(!worker_cancel.is_cancelled());
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 4);
    assert_eq!(governor.status().reserved, request());
    drop(handle);
    assert!(worker_cancel.is_cancelled());
    {
        let mut status = observer.subscribe();
        let retiring = tokio::time::timeout(
            Duration::from_secs(10),
            status.wait_for(|state| {
                matches!(
                    state.phase,
                    OperationPhase::Retiring | OperationPhase::Terminal
                )
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(retiring.phase, OperationPhase::Retiring);
        assert!(retiring.terminal.is_none());
    }
    assert_eq!(governor.status().reserved, request());
    assert!(matches!(
        governor.try_admit(request()),
        Err(AdmissionError::Busy { .. })
    ));
    assert!(!runtime.release_completed(id));
    assert!(matches!(
        runtime.start(|_| async { Ok(()) }),
        Err(RuntimeError::RegistryFull)
    ));
    release.send(()).unwrap();
    let outcome = tokio::time::timeout(Duration::from_secs(10), observer.wait())
        .await
        .unwrap();
    assert!(matches!(
        &*outcome,
        OperationOutcome::Failed(RuntimeError::Cancelled)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), b"data");
    assert_eq!(governor.status().reserved, ResourceRequest::default());
    // Terminal outcomes still occupy the bounded registry until explicitly released.
    assert!(matches!(
        runtime.start(|_| async { Ok(()) }),
        Err(RuntimeError::RegistryFull)
    ));
    assert!(runtime.release_completed(id));
    let mut next = runtime.start(|_| async { Ok(()) }).unwrap();
    assert!(matches!(
        &*next.wait().await,
        OperationOutcome::Completed(())
    ));
    assert!(runtime.release_completed(next.id()));
    runtime.shutdown().await;
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}
#[tokio::test]
async fn stale_results_are_rejected_and_retained_outputs_stay_charged() {
    let (runtime, governor) = runtime::<()>();
    let observed = governor.clone();
    let mut handle = runtime
        .start(move |mut scope| async move {
            let worker = scope.spawn(request(), retained(), |_| async { vec![1u8; 8] })?;
            let result = worker.wait().await?;
            assert_eq!(observed.status().reserved, retained());
            scope.next_attempt()?;
            assert!(matches!(
                scope.accept(result),
                Err(RuntimeError::StaleResult)
            ));
            assert_eq!(observed.status().reserved, ResourceRequest::default());
            let worker = scope.spawn(request(), retained(), |_| async { 42 })?;
            let output = scope.accept(worker.wait().await?)?;
            assert_eq!(*output, 42);
            assert_eq!(observed.status().reserved, retained());
            scope.retire().await?;
            assert_eq!(observed.status().reserved, retained());
            drop(output);
            Ok(())
        })
        .unwrap();
    assert!(matches!(
        &*handle.wait().await,
        OperationOutcome::Completed(())
    ));
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}
#[tokio::test]
async fn failed_replacement_admission_does_not_invalidate_usable_attempt() {
    let (runtime, _) = runtime::<()>();
    let mut handle = runtime
        .start(|mut scope| async move {
            let worker = scope.spawn(request(), retained(), |_| async { 7 })?;
            let result = worker.wait().await?;
            assert!(matches!(
                scope.spawn(request(), retained(), |_| async { 8 }),
                Err(RuntimeError::Admission(AdmissionError::Busy { .. }))
            ));
            assert_eq!(*scope.accept(result)?, 7);
            Ok(())
        })
        .unwrap();
    assert!(matches!(
        &*handle.wait().await,
        OperationOutcome::Completed(())
    ));
}
#[tokio::test]
async fn panicking_driver_still_retires_its_workers() {
    let (runtime, governor) = runtime::<()>();
    let mut handle = runtime
        .start(|scope| async move {
            scope.spawn(request(), ResourceRequest::default(), |cancel| async move {
                cancel.cancelled().await
            })?;
            panic!("fixture driver failure");
        })
        .unwrap();
    assert!(matches!(
        &*handle.wait().await,
        OperationOutcome::Failed(RuntimeError::Panicked)
    ));
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}
#[tokio::test]
async fn completed_registry_is_bounded_until_explicit_release() {
    let runtime = OperationRuntime::new(ResourceGovernor::new(request()), 1);
    let mut handle = runtime.start(|_| async { Ok(1) }).unwrap();
    handle.wait().await;
    assert!(matches!(
        runtime.start(|_| async { Ok(2) }),
        Err(RuntimeError::RegistryFull)
    ));
    assert!(runtime.release_completed(handle.id()));
    let mut second = runtime.start(|_| async { Ok(2) }).unwrap();
    assert!(matches!(
        &*second.wait().await,
        OperationOutcome::Completed(2)
    ));
}

#[tokio::test]
async fn unobserved_worker_panic_cannot_be_reported_as_completed() {
    let (runtime, governor) = runtime::<()>();
    let mut handle = runtime
        .start(|scope| async move {
            drop(
                scope.spawn(request(), ResourceRequest::default(), |_| async {
                    panic!("worker fixture")
                })?,
            );
            Ok(())
        })
        .unwrap();
    assert!(matches!(
        &*handle.wait().await,
        OperationOutcome::Failed(RuntimeError::Panicked)
    ));
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_serializes_with_admission_and_concurrent_shutdown_waits() {
    let (runtime, governor) = runtime::<()>();
    let runtime = Arc::new(runtime);
    let start_barrier = Arc::new(tokio::sync::Barrier::new(2));
    let admission_runtime = runtime.clone();
    let admission_barrier = start_barrier.clone();
    let submit = tokio::spawn(async move {
        admission_barrier.wait().await;
        admission_runtime.start(|scope| async move {
            let worker =
                scope.spawn(request(), ResourceRequest::default(), |cancel| async move {
                    cancel.cancelled().await
                })?;
            drop(worker);
            Ok(())
        })
    });
    start_barrier.wait().await;
    let ((), ()) = tokio::join!(runtime.shutdown(), runtime.shutdown());
    match submit.await.unwrap() {
        Ok(mut handle) => {
            handle.wait().await;
        }
        Err(RuntimeError::Closed) => {}
        Err(error) => panic!("unexpected submission result: {error}"),
    }
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}

#[tokio::test]
async fn preparation_retirement_does_not_cancel_authorized_publication() {
    let (runtime, _) = runtime::<()>();
    let mut handle = runtime
        .start(|scope| async move {
            let operation_cancel = scope.cancellation();
            let worker =
                scope.spawn(request(), ResourceRequest::default(), |cancel| async move {
                    cancel.cancelled().await
                })?;
            drop(worker);
            scope.retire().await?;
            assert!(!operation_cancel.is_cancelled());
            Ok(())
        })
        .unwrap();
    assert!(matches!(
        &*handle.wait().await,
        OperationOutcome::Completed(())
    ));
}

#[tokio::test]
async fn publication_receipt_survives_cancellation_after_worker_completion() {
    let (runtime, governor) = runtime::<RetainedOutput<u8>>();
    let mut handle = runtime
        .start(|scope| async move {
            let worker = scope.spawn_blocking(request(), retained(), |_| 42)?;
            let result = worker.wait().await?;
            scope.cancellation().cancel();
            scope.accept_publication(result)
        })
        .unwrap();
    let outcome = handle.wait().await;
    assert!(matches!(&*outcome, OperationOutcome::Completed(value) if **value == 42));
    assert_eq!(governor.status().reserved, retained());
    assert!(runtime.release_completed(handle.id()));
    drop(outcome);
    drop(handle);
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}

#[tokio::test]
async fn ephemeral_preparations_retire_abandoned_results_and_registry_entries() {
    let governor = ResourceGovernor::new(request());
    let runtime = OperationRuntime::<()>::new(governor.clone(), 1);
    for _ in 0..8 {
        let (started, ready) = oneshot::channel();
        let handle = runtime
            .start_ephemeral(move |scope| async move {
                let worker = scope.spawn(
                    request(),
                    ResourceRequest::default(),
                    move |cancel| async move {
                        let _ = started.send(());
                        cancel.cancelled().await;
                    },
                )?;
                worker.wait().await?;
                Ok(())
            })
            .unwrap();
        let id = handle.id();
        let mut observer = runtime.observe(id).unwrap();
        ready.await.unwrap();
        drop(handle);
        observer.wait().await;
        assert!(runtime.observe(id).is_none());
        assert_eq!(governor.status().reserved, ResourceRequest::default());
    }
    runtime.shutdown().await;
}

#[tokio::test]
async fn retained_output_can_release_unused_allowance_but_cannot_grow_authority() {
    let (runtime, governor) = runtime::<()>();
    let observed = governor.clone();
    let mut handle = runtime
        .start(move |mut scope| async move {
            let worker = scope.spawn(request(), retained(), |_| async { 42 })?;
            let value = scope.accept(worker.wait().await?)?;
            let smaller = ResourceRequest {
                memory_bytes: 4,
                ..Default::default()
            };
            let value = value.shrink_resources(smaller)?;
            assert_eq!(*value, 42);
            assert_eq!(observed.status().reserved, smaller);
            assert!(matches!(
                value.shrink_resources(retained()),
                Err(AdmissionError::InvalidTransfer)
            ));
            assert_eq!(observed.status().reserved, ResourceRequest::default());
            Ok(())
        })
        .unwrap();
    assert!(matches!(
        &*handle.wait().await,
        OperationOutcome::Completed(())
    ));
    runtime.shutdown().await;
    assert_eq!(governor.status().reserved, ResourceRequest::default());
}
