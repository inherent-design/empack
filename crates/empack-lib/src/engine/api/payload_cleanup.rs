//! Explicit maintenance for a selected root's settled staging, through normal approval.
use super::*;
use crate::engine::{
    publication::{PreparedPayloadRetirement, Publisher},
    runtime::WorkScope,
    snapshot::ProjectReadRoot,
};
use sha2::{Digest, Sha256};

#[derive(Clone)]
pub struct PayloadCleanPreview {
    pub plan: PlanId,
    pub operation: String,
    pub files: Vec<String>,
    /// Logical lengths, not exclusive physical savings.
    pub bytes: u64,
    pub replacement: ReplacementSummary,
}
pub struct PayloadCleanReceipt {
    pub plan: PlanId,
    /// Original publication facts remain distinct from this cleanup attempt.
    pub publication: PublicationReceipt,
    pub removed_files: u64,
    pub removed_bytes: u64,
}
pub(super) struct PreparedPayloadCleanup {
    pub(super) view: PayloadCleanPreview,
    root: ProjectReadRoot,
    selection: PreparedPayloadRetirement,
}
impl Engine {
    /// None means no committed journal in the selected existing root. This creates no state.
    pub async fn prepare_payload_cleanup(
        &self,
        project: PathBuf,
    ) -> Result<Option<PreparedOperation>> {
        ensure!(
            project.is_absolute(),
            "Cleanup project selection must be absolute"
        );
        let owner = self.owner.clone();
        let config = self.config.clone();
        let (sender, receiver) = oneshot::channel();
        let mut handle = self
            .preparations
            .start_ephemeral(move |mut scope| async move {
                let result = prepare(project, &config, &mut scope).await.map(|data| {
                    data.map(|data| {
                        let data = data.map(|value| PreparedKind::PayloadClean(Box::new(value)));
                        PreparedOperation {
                            owner,
                            view: Box::new(data.view()),
                            data: Box::new(data),
                        }
                    })
                });
                let _ = sender.send(result);
                Ok(())
            })?;
        let outcome = handle.wait().await;
        if let OperationOutcome::Failed(error) = &*outcome {
            return Err(error.clone().into());
        }
        receiver
            .await
            .context("Payload cleanup preparation was not retained")?
    }
}
async fn prepare(
    project: PathBuf,
    config: &EngineConfig,
    scope: &mut WorkScope,
) -> Result<Option<RetainedOutput<PreparedPayloadCleanup>>> {
    let state = config.state_root.clone();
    let work = scope.spawn_blocking(
        config.resources.capture,
        config.resources.prepared,
        move |cancel| {
            cancel.check()?;
            let root = ProjectReadRoot::open(&project)?;
            let Some(publisher) = Publisher::open_existing(&state)? else {
                return Ok(None);
            };
            let Some(selection) = publisher.prepare_payload_retirement(&root, &cancel)? else {
                return Ok(None);
            };
            let mut digest = Sha256::new();
            digest.update(b"empack-settled-payload-cleanup-v1\0");
            digest.update(selection.basis());
            let files = selection.files().map(|(name, _)| name.to_owned()).collect();
            let view = PayloadCleanPreview {
                plan: PlanId(
                    NEXT_PLAN
                        .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                        .map_err(|_| anyhow::anyhow!("Plan identifier exhausted"))?,
                ),
                operation: selection.operation().to_owned(),
                files,
                bytes: selection.bytes(),
                replacement: ReplacementSummary::from_digest(digest.finalize().into()),
            };
            Ok::<_, anyhow::Error>(Some(PreparedPayloadCleanup {
                view,
                root,
                selection,
            }))
        },
    )?;
    let data = scope.accept(work.wait().await?)?.transpose()?;
    if data.is_none() {
        return Ok(None);
    }
    Ok(Some(
        data.map(|value| value.expect("observed cleanup selection")),
    ))
}
pub(super) async fn run(
    prepared: RetainedOutput<PreparedPayloadCleanup>,
    config: EngineConfig,
    scope: WorkScope,
) -> Result<ExecutionOutcome, RuntimeError> {
    let cancel = scope.cancellation();
    let result: Result<RetainedOutput<PayloadCleanReceipt>> = async {
        let work = scope.spawn_blocking(
            config.resources.assembly,
            config.resources.receipt,
            move |cancel| {
                cancel.check()?;
                let (prepared, _reservation) = prepared.into_parts();
                let publisher = Publisher::open_existing(&config.state_root)?
                    .context("Cleanup state disappeared")?;
                let retired = publisher.retire_prepared_payloads(
                    &prepared.root,
                    prepared.selection,
                    &cancel,
                )?;
                Ok::<_, anyhow::Error>(PayloadCleanReceipt {
                    plan: prepared.view.plan,
                    publication: retired.publication,
                    removed_files: retired.removed_files,
                    removed_bytes: retired.removed_bytes,
                })
            },
        )?;
        scope
            .accept_publication(work.wait().await.map_err(PublicationWorkerFailed)?)?
            .transpose()
    }
    .await;
    Ok(match result {
        Ok(receipt) => {
            let failure = receipt
                .publication
                .retirement_warning()
                .map(|message| anyhow::anyhow!(message.to_owned()));
            let receipt = ExecutionReceipt::PayloadClean(Box::new(receipt));
            match failure {
                Some(cause) => ExecutionOutcome::PartiallyCompleted { receipt, cause },
                None => ExecutionOutcome::Completed(receipt),
            }
        }
        Err(error) => ExecutionOutcome::failed(error, cancel.is_cancelled()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{api::tests as fixtures, publication::tests as publications};
    use std::fs;
    fn grant(prepared: &PreparedOperation) -> ExecutionGrant {
        ExecutionGrant {
            plan: prepared.view().plan(),
            replacement: prepared.view().replacement(),
            network: NetworkPermission::Offline,
            run_installer: false,
            run_runtime: false,
        }
    }
    #[tokio::test]
    async fn cleanup_has_no_absent_state_effect_and_refuses_active_recovery() {
        let host = tempfile::tempdir().unwrap();
        let project = host.path().join("project");
        fs::create_dir(&project).unwrap();
        let state = host.path().join("state");
        let (engine, governor) = fixtures::engine(state.clone());
        assert!(
            engine
                .prepare_payload_cleanup(project.clone())
                .await
                .unwrap()
                .is_none()
        );
        assert!(!state.exists());
        publications::interrupted_fixture(&project, &state);
        let before = crate::test_support::file_bytes(host.path());
        assert!(engine.prepare_payload_cleanup(project).await.is_err());
        assert_eq!(crate::test_support::file_bytes(host.path()), before);
        engine.shutdown().await;
        assert_eq!(governor.status().reserved, ResourceRequest::default());
    }
    #[tokio::test]
    async fn cleanup_requires_exact_grant_and_retains_original_publication_receipt() {
        let host = tempfile::tempdir().unwrap();
        let project = host.path().join("project");
        fs::create_dir(&project).unwrap();
        let state = host.path().join("state");
        publications::committed_retirement_fixture(&project, &state);
        let (engine, governor) = fixtures::engine(state);
        let before = crate::test_support::file_bytes(&project);
        let prepared = engine
            .prepare_payload_cleanup(project.clone())
            .await
            .unwrap()
            .unwrap();
        let mut wrong = grant(&prepared);
        wrong.replacement = None;
        assert!(prepared.authorize(wrong).is_err());
        let prepared = engine
            .prepare_payload_cleanup(project.clone())
            .await
            .unwrap()
            .unwrap();
        let view = prepared.view().payload_clean().unwrap().clone();
        assert_eq!(view.files.len(), 3);
        assert!(!prepared.view().needs_network());
        assert!(!prepared.view().runs_installer());
        let permission = grant(&prepared);
        let mut handle = engine
            .start(prepared.authorize(permission).unwrap())
            .unwrap();
        let outcome = handle.wait().await;
        match &*outcome {
            OperationOutcome::Completed(ExecutionOutcome::Completed(
                ExecutionReceipt::PayloadClean(receipt),
            )) => {
                assert_eq!(receipt.removed_bytes, view.bytes);
                assert_eq!(receipt.removed_files, 3);
                assert_eq!(receipt.publication.operation, view.operation);
                assert_eq!(
                    receipt.publication.disposition,
                    crate::engine::publication::PublicationDisposition::Published
                );
            }
            _ => panic!("cleanup did not return its known result"),
        }
        assert_eq!(crate::test_support::file_bytes(&project), before);
        engine.release_completed(handle.id());
        drop((outcome, handle));
        let prepared = engine
            .prepare_payload_cleanup(project)
            .await
            .unwrap()
            .unwrap();
        assert!(prepared.view().payload_clean().unwrap().files.is_empty());
        drop(prepared);
        engine.shutdown().await;
        assert_eq!(governor.status().reserved, ResourceRequest::default());
    }
    #[tokio::test]
    async fn cleanup_rejects_cross_engine_admission_and_changed_journal() {
        let host = tempfile::tempdir().unwrap();
        let project = host.path().join("project");
        fs::create_dir(&project).unwrap();
        let state = host.path().join("state");
        publications::committed_retirement_fixture(&project, &state);
        let (engine, _) = fixtures::engine(state.clone());
        let (other, _) = fixtures::engine(state.clone());
        let prepared = engine
            .prepare_payload_cleanup(project.clone())
            .await
            .unwrap()
            .unwrap();
        let permission = grant(&prepared);
        assert!(
            other
                .start(prepared.authorize(permission).unwrap())
                .is_err()
        );
        let prepared = engine
            .prepare_payload_cleanup(project.clone())
            .await
            .unwrap()
            .unwrap();
        let permission = grant(&prepared);
        let journal = fs::read_dir(&state)
            .unwrap()
            .map(|e| e.unwrap().path().join("journal.json"))
            .find(|p| p.is_file())
            .unwrap();
        let mut wire: serde_json::Value =
            serde_json::from_slice(&fs::read(&journal).unwrap()).unwrap();
        wire["committed"] = false.into();
        fs::write(&journal, serde_json::to_vec(&wire).unwrap()).unwrap();
        let before = crate::test_support::file_bytes(host.path());
        let mut handle = engine
            .start(prepared.authorize(permission).unwrap())
            .unwrap();
        let outcome = handle.wait().await;
        assert!(matches!(
            &*outcome,
            OperationOutcome::Completed(ExecutionOutcome::FailedBeforePublication(_))
        ));
        assert_eq!(crate::test_support::file_bytes(host.path()), before);
        engine.release_completed(handle.id());
        drop((outcome, handle));
        engine.shutdown().await;
        other.shutdown().await;
    }
}
