//! Project artifact cleanup and disposable content eviction have separate receipts.
use super::*;
use crate::engine::{
    api::{CacheCleanRequest, CleanRequest, SavedBuildRecord},
    content::store::{ContentStoreLimits, FileContentStore},
};

#[derive(Clone, Copy)]
struct Selection {
    artifacts: bool,
    cache: bool,
    continuation: bool,
    import: bool,
    sync: bool,
    retained: bool,
    recovery: bool,
}
impl Selection {
    fn parse(targets: &[String]) -> Result<Self> {
        let mut value = Self {
            artifacts: targets.is_empty(),
            cache: false,
            continuation: false,
            import: false,
            sync: false,
            retained: false,
            recovery: false,
        };
        for target in targets {
            match target.as_str() {
                "builds" => value.artifacts = true,
                "cache" => value.cache = true,
                "continuation" => value.continuation = true,
                "import" => value.import = true,
                "sync" => value.sync = true,
                "retained" => value.retained = true,
                "recovery" => value.recovery = true,
                "all" => {
                    value.artifacts = true;
                    value.cache = true;
                }
                _ => {
                    anyhow::bail!(
                        "Unknown cleanup target {target:?}; choose builds, cache, continuation, import, sync, retained, recovery or all"
                    )
                }
            }
        }
        ensure!(
            !(value.artifacts && value.recovery),
            "Build cleanup creates a new operation; run clean recovery separately from builds or all"
        );
        Ok(value)
    }
}
/// Inspect every selected scope before approval. Artifact publication and cache eviction are
/// separate operations; a later failure reports earlier completed work without claiming rollback.
pub async fn clean(session: &dyn Session, targets: &[String]) -> Result<()> {
    let selected = Selection::parse(targets)?;
    let invocation = session.invocation().current_dir()?;
    let cache = if selected.cache {
        Some(content_cache_root(
            session.config().app_config(),
            &invocation,
        )?)
    } else {
        None
    };
    clean_selected(session, selected, cache).await
}
async fn clean_selected(
    session: &dyn Session,
    selected: Selection,
    cache: Option<PathBuf>,
) -> Result<()> {
    session.process().check_cancelled()?;
    let (invocation, project) = project_path(session)?;
    let config = session.config().app_config();
    let store = if let Some(cache) = &cache {
        let store = FileContentStore::open_existing(cache, ContentStoreLimits::default())?;
        if store.is_some() && selected.artifacts && project.join("dist").exists() {
            let cache = cache.canonicalize()?;
            let artifacts = project.join("dist").canonicalize()?;
            ensure!(
                !cache.starts_with(&artifacts) && !artifacts.starts_with(&cache),
                "Artifact and content-cache cleanup scopes overlap"
            );
        }
        store
    } else {
        None
    };
    let has_store = store.is_some();
    let engine = engine(config, &invocation)?;
    let engine = match store {
        Some(store) => engine.with_content_store(store),
        None => engine,
    };
    let result = async {
        let mut plans = Vec::new();
        if selected.artifacts {
            let prepared =
                match cancellable(session, engine.prepare(project.clone(), CleanRequest::Artifacts)).await?
                {
                    Preparation::Ready(value) => value,
                    Preparation::NeedsInput(_) => {
                        anyhow::bail!("Artifact cleanup unexpectedly requires content")
                    }
                };
            let view = prepared.view().clean().context("Missing cleanup preview")?;
            show_changes(session, &view.files)?;
            session.display().status().info(&format!(
                "Remove {} logical bytes of build artifacts; keep the committed operation receipt",
                view.removed_bytes
            ));
            if !view.files.changes().is_empty() {
                plans.push(("Artifact cleanup", prepared));
            }
        }
        if selected.cache {
            if has_store {
                let prepared = cancellable(
                    session,
                    engine.prepare_cache_cleanup(CacheCleanRequest::All),
                )
                .await?;
                let view = prepared
                    .view()
                    .cache_clean()
                    .context("Missing cache cleanup preview")?;
                session.display().status().info(&format!(
                    "Content cache: {}", cache.as_ref().context("Missing selected cache directory")?.display()
                ));
                session.display().status().info(&format!(
                    "Remove {} (up to {} bytes)", counted(view.objects.len(), "cached file", "cached files"), view.bytes
                ));
                if !view.objects.is_empty() {
                    plans.push(("Content cache cleanup", prepared));
                }
            } else {
                session
                    .display()
                    .status()
                    .info("No cached content found");
            }
        }
        if selected.recovery {
            if let Some(prepared) = cancellable(session, engine.prepare_payload_cleanup(project.clone())).await? {
                let view = prepared.view().payload_clean().context("Missing recovery-image cleanup preview")?;
                session.display().status().info(&format!(
                    "Retire {} settled recovery images ({} logical bytes) from {}; keep its journal and installed release assets",
                    view.files.len(), view.bytes, view.operation
                ));
                if !view.files.is_empty() { plans.push(("Recovery-image cleanup", prepared)); }
            } else {
                session.display().status().info("No committed recovery images found for this project");
            }
        }
        let saved = if selected.continuation {
            let saved = cancellable(session, engine.observe_saved_build(project.clone())).await?;
            session.display().status().info(if saved.is_some() {
                "Discard this project's saved build recipe; retained content and recovery journals remain"
            } else {
                "No saved build recipe to discard"
            });
            saved
        } else { None };
        let pending_import = if selected.import {
            let selected_project = project.clone();
            let state = state_root(config, &invocation)?;
            let observed = scoped(session, governor(config), move |mut scope| async move {
                crate::engine::import::observe_pending_import(&mut scope, state, selected_project).await
            }).await?;
            session.display().status().info(if observed.is_some() {
                "Discard this destination's saved import; retained content remains"
            } else { "No saved import to discard" });
            observed
        } else { None };
        let pending_sync = if selected.sync {
            let state = state_root(config, &invocation)?;
            let observed = scoped(session, governor(config), move |mut scope| async move {
                crate::engine::synchronization::suspension::observe_pending_sync(&mut scope, state, project).await
            }).await?;
            session.display().status().info(if observed.is_some() { "Discard this project's saved synchronization; retained content remains" } else { "No saved synchronization to discard" });
            observed
        } else { None };
        let retained = if selected.retained {
            let state = state_root(config, &invocation)?;
            let plan = scoped(session, governor(config), move |mut scope| async move {
                crate::engine::retained_cleanup::prepare(&mut scope, state).await
            }).await?;
            if let Some(plan) = &plan {
                for category in plan.preserved() { session.display().status().info(&format!("Preserve {category}: saved records still exist")); }
                for (category, objects, bytes) in plan.selected()? { session.display().status().info(&format!("Reclaim {category}: {objects} objects, up to {bytes} bytes")); }
            }
            plan.filter(|plan| !plan.is_empty())
        } else { None };
        apply_cleanup(session, &engine, plans, saved, pending_import, pending_sync, retained).await
    }
    .await;
    engine.shutdown().await;
    result
}
async fn apply_cleanup(
    session: &dyn Session,
    engine: &Engine,
    plans: Vec<(&'static str, PreparedOperation)>,
    saved: Option<SavedBuildRecord>,
    pending_import: Option<crate::engine::import::PendingImportCleanup>,
    pending_sync: Option<crate::engine::synchronization::suspension::PendingSyncCleanup>,
    retained: Option<crate::engine::retained_cleanup::RetainedCleanupPlan>,
) -> Result<()> {
    if plans.is_empty()
        && saved.is_none()
        && pending_import.is_none()
        && pending_sync.is_none()
        && retained.is_none()
    {
        session.display().status().complete("Nothing to clean.");
        return Ok(());
    }
    if plans.len()
        + usize::from(saved.is_some())
        + usize::from(pending_import.is_some())
        + usize::from(pending_sync.is_some())
        + usize::from(retained.is_some())
        > 1
    {
        session.display().status().info("Selected cleanup scopes are separate operations; completed work is retained if a later operation fails");
    }
    if !approve(session, "Cleanup")? {
        return Ok(());
    }
    let mut completed = Vec::new();
    for (label, prepared) in plans {
        execute_approved(session, engine, prepared, label, describe_receipt)
            .await
            .with_context(|| {
                if completed.is_empty() {
                    "Cleanup did not complete any earlier scope".to_owned()
                } else {
                    format!(
                        "Cleanup is incomplete; already completed: {}",
                        completed.join(", ")
                    )
                }
            })?;
        completed.push(label);
    }
    if let Some(saved) = saved {
        let result = cancellable(session, engine.discard_saved_build(saved)).await;
        match result {
            Ok(true) => session.display().status().complete("Discarded saved build"),
            Ok(false) => anyhow::bail!(
                "Saved build record changed or disappeared; no record was discarded; earlier completed scopes: {}",
                completed.join(", ")
            ),
            Err(error) => {
                return Err(error.context(format!(
                    "Saved build cleanup failed; earlier completed scopes: {}",
                    completed.join(", ")
                )));
            }
        }
        completed.push("Saved build cleanup");
    }
    if let Some(saved) = pending_import {
        let result = scoped(
            session,
            governor(session.config().app_config()),
            move |mut scope| async move {
                crate::engine::import::discard_observed_import(&mut scope, saved).await
            },
        )
        .await
        .with_context(|| {
            format!(
                "Import cleanup failed; earlier completed scopes: {}",
                completed.join(", ")
            )
        })?;
        ensure!(
            result,
            "Saved import changed or disappeared; no import record was discarded; earlier completed scopes: {}",
            completed.join(", ")
        );
        session
            .display()
            .status()
            .complete("Discarded saved import");
        completed.push("Saved import cleanup");
    }
    if let Some(saved) = pending_sync {
        let removed = scoped(
            session,
            governor(session.config().app_config()),
            move |mut scope| async move {
                crate::engine::synchronization::suspension::discard_observed_sync(&mut scope, saved)
                    .await
            },
        )
        .await
        .with_context(|| {
            format!(
                "Synchronization cleanup failed; earlier completed scopes: {}",
                completed.join(", ")
            )
        })?;
        ensure!(
            removed,
            "Saved synchronization changed or disappeared; earlier completed scopes: {}",
            completed.join(", ")
        );
        session
            .display()
            .status()
            .complete("Discarded saved synchronization");
        completed.push("Saved synchronization cleanup");
    }
    if let Some(plan) = retained {
        let reclaimed = scoped(
            session,
            governor(session.config().app_config()),
            move |mut scope| async move {
                crate::engine::retained_cleanup::execute(&mut scope, plan).await
            },
        )
        .await
        .with_context(|| {
            format!(
                "Retained-input cleanup failed; earlier completed scopes: {}",
                completed.join(", ")
            )
        })?;
        for (category, bytes) in reclaimed {
            session
                .display()
                .status()
                .complete(&format!("Reclaimed {bytes} bytes from {category}"));
        }
    }

    Ok(())
}
fn describe_receipt(receipt: &ExecutionReceipt) -> Result<String> {
    match receipt {
        ExecutionReceipt::Clean(receipt) => Ok(format!(
            "Removed {} ({} bytes); operation receipt retained",
            counted(
                receipt.publication.changed_files,
                "artifact file",
                "artifact files"
            ),
            receipt.removed_bytes
        )),
        ExecutionReceipt::PayloadClean(receipt) => Ok(format!(
            "Retired {} recovery images ({} logical bytes); operation receipt retained",
            receipt.removed_files, receipt.removed_bytes
        )),
        ExecutionReceipt::CacheClean(receipt) => {
            let mut summary = format!(
                "Removed {} ({} bytes)",
                counted(receipt.objects.removed.len(), "cached file", "cached files"),
                receipt
                    .objects
                    .removed
                    .iter()
                    .map(|object| u128::from(object.bytes))
                    .sum::<u128>()
            );
            if !receipt.objects.retained.is_empty() {
                summary.push_str(&format!(
                    "; kept {}",
                    counted(receipt.objects.retained.len(), "file", "files")
                ));
            }
            Ok(summary)
        }
        _ => anyhow::bail!("Unexpected cleanup receipt"),
    }
}

#[cfg(test)]
mod tests;
