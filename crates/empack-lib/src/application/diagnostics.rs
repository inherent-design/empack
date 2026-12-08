//! Human failure presentation uses the same typed facts as preparation.
use crate::engine::instance::{InstanceAction, InstanceConflicts};
use crate::terminal::display_line;

#[derive(Debug)]
struct LookupFailureContext {
    message: String,
    cause_frames: Option<usize>,
    independent: bool,
}
impl std::fmt::Display for LookupFailureContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)?;
        if self.independent {
            f.write_str("; --continue-independent cannot skip a failed lookup")?;
        }
        Ok(())
    }
}
impl std::error::Error for LookupFailureContext {}
pub(crate) fn lookup_context(
    error: anyhow::Error,
    message: String,
    independent: bool,
) -> anyhow::Error {
    // Rewrapping must not authorize shortening an earlier failure again: it
    // may already carry another owner's terminal or retirement context.
    let cause_frames = (!error.is::<LookupFailureContext>()).then(|| error.chain().count());
    error.context(LookupFailureContext {
        message,
        cause_frames,
        independent,
    })
}

#[derive(Debug)]
pub(crate) struct ReportedCheckFailure {
    pub instance: bool,
    pub cause_frames: usize,
}
impl std::fmt::Display for ReportedCheckFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.instance {
            "Instance check failed."
        } else {
            "Project check failed."
        })
    }
}
impl std::error::Error for ReportedCheckFailure {}
pub(crate) fn check_reported(error: anyhow::Error, instance: bool) -> anyhow::Error {
    let cause_frames = error.chain().count();
    error.context(ReportedCheckFailure {
        instance,
        cause_frames,
    })
}

/// Render a completed command error without dropping its outer failure context.
pub fn message(error: &anyhow::Error) -> String {
    let Some((index, conflicts)) = error.chain().enumerate().find_map(|(index, cause)| {
        cause
            .downcast_ref::<InstanceConflicts>()
            .map(|value| (index, value))
    }) else {
        return general(error);
    };
    let mut lines = Vec::new();
    for cause in error.chain().take(index) {
        lines.push(cause.to_string());
    }
    lines.push("Instance has unresolved file conflicts".into());
    let command = match conflicts.action {
        InstanceAction::Ensure => "ensure",
        InstanceAction::Apply if conflicts.authenticated_release => "update",
        InstanceAction::Apply => "install",
        InstanceAction::Repair => "repair",
        InstanceAction::ChangeChoices => "options",
        InstanceAction::Rollback => "rollback",
    };
    lines.push(format!(
        "For instance {command}, choose one option per file ({}):",
        super::shell::NAME
    ));
    for file in &conflicts.files {
        lines.push(String::new());
        lines.push(format!(
            "{}: {}",
            display_line(&file.path),
            file.explanation()
        ));
        if file.reason == empack_core::instance::FileConflict::WrongKind {
            lines
                .push("    Move the blocking directory to a safe location before retrying.".into());
            continue;
        }
        let Some(destination) = super::shell::quote(&file.destination) else {
            lines.push("    These paths cannot be shown as safe shell arguments; use the original path when choosing an explicit file decision.".into());
            continue;
        };
        if file.can_preserve() {
            lines.push(format!(
                "    --preserve={destination}  {}",
                if file.incoming_policy == Some(empack_core::instance::FilePolicy::Managed) {
                    "Keep your file as a local override"
                } else {
                    "Keep your file outside the release"
                }
            ));
        }
        if file.can_replace() {
            lines.push(format!(
                "    --replace={destination}  {}",
                if file.incoming_policy.is_none() {
                    "Remove your edited file"
                } else if file.incoming_policy == Some(empack_core::instance::FilePolicy::Seed) {
                    "Use the release default"
                } else if file.existing_file {
                    "Replace your file with the release version; empack will manage it"
                } else {
                    "Create the release file; empack will manage it"
                }
            ));
        }
        if file.can_merge()
            && let Some(argument) = super::shell::association(&file.destination, "FILE")
        {
            lines.push(format!(
                "    --merge={argument}  Use your prepared merged file as a local override"
            ));
        }
    }
    lines.join("\n")
}

fn general(error: &anyhow::Error) -> String {
    if let Some(reported) = error.downcast_ref::<ReportedCheckFailure>() {
        use crate::engine::diagnostics::{Diagnostic, RecoveryClassification};
        let ordinary = error.downcast_ref::<Diagnostic>().is_none_or(|diagnostic| {
            diagnostic.runtime_failures.is_empty()
                && !matches!(
                    diagnostic.code,
                    crate::engine::diagnostics::DiagnosticCode::RecoveryRequired
                        | crate::engine::diagnostics::DiagnosticCode::ExecutionUncertain
                        | crate::engine::diagnostics::DiagnosticCode::RuntimeRecoveryRequired
                )
                && matches!(
                    diagnostic.recovery,
                    RecoveryClassification::Unclassified | RecoveryClassification::NotPublished
                )
        });
        // Extra contexts added after the report can contain a distinct retirement or
        // recovery failure. Keep their complete chain instead of treating it as repetition.
        if ordinary
            && error.chain().count() == reported.cause_frames + 1
            && !error.is::<crate::engine::publication::RecoveryLocation>()
        {
            return reported.to_string();
        }
    }
    if let Some(message) = required_selection(error) {
        return message;
    }
    // Anyhow exposes typed context through downcast_ref, but its std::error
    // chain can contain opaque context wrappers. Never drop a frame based on
    // a failed downcast or its wording; each owner supplies readable Display.
    if error
        .downcast_ref::<crate::engine::diagnostics::Diagnostic>()
        .is_some()
        || error
            .downcast_ref::<crate::engine::publication::RecoveryLocation>()
            .is_some()
    {
        error
            .chain()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        format!("{error:#}")
    }
}

fn required_selection(error: &anyhow::Error) -> Option<String> {
    use crate::engine::{
        diagnostics::{Diagnostic, DiagnosticCode, DiagnosticPhase, RecoveryClassification},
        providers::CatalogError,
    };
    let context = error.downcast_ref::<LookupFailureContext>()?;
    // Only this owner's lookup context can be shortened. A later failure is
    // independent evidence, even when its inner cause is still a missing version.
    if error.chain().count() != context.cause_frames? + 1 {
        return None;
    }
    let diagnostic = error.downcast_ref::<Diagnostic>()?;
    let required = diagnostic.required_dependency.as_ref()?;
    if diagnostic.code != DiagnosticCode::DependencyResolutionRequired
        || diagnostic.phase != DiagnosticPhase::Preparation
        || !matches!(
            diagnostic.recovery,
            RecoveryClassification::Unclassified | RecoveryClassification::NotPublished
        )
        || !matches!(
            error.downcast_ref::<CatalogError>(),
            Some(CatalogError::NoCompatibleSelection)
        )
        || !diagnostic.runtime_failures.is_empty()
        || error.is::<crate::engine::publication::RecoveryLocation>()
    {
        return None;
    }
    let loader = match required.loader.as_str() {
        "vanilla" => "Vanilla",
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        value => value,
    };
    let releases = match required.releases.as_str() {
        "stable-only" => "stable only",
        "prefer-stable" => "prefer stable",
        "stable-and-beta" => "stable + beta",
        "any" => "all release channels",
        value => value,
    };
    let mut text = format!(
        "Could not resolve dependencies: a required dependency has no compatible version\n\nRequired: {}\n    From: {}\n    Expected: {} | {} | {}\n    Received: None compatible",
        display_line(&required.required),
        display_line(&required.from),
        display_line(&required.game_versions.join(", ")),
        display_line(loader),
        display_line(releases)
    );
    if context.independent {
        text.push_str("\n\nFailed lookups cannot be skipped with --continue-independent.");
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::instance::InstanceConflict;
    use empack_core::instance::{FileConflict, FilePolicy};

    #[test]
    fn reported_check_failure_keeps_new_context_recovery_and_exit_classification() {
        let error = anyhow::Error::new(crate::engine::providers::CatalogError::NotFound);
        let code = crate::application::classify_error(&error);
        let reported = check_reported(error, false);
        assert_eq!(message(&reported), "Project check failed.");
        assert_eq!(crate::application::classify_error(&reported), code);
        let later = reported.context("Terminal restoration failed after the check");
        let text = message(&later);
        assert!(
            text.contains("Terminal restoration failed after the check"),
            "{text}"
        );
        assert!(
            text.contains("Provider project or file was not found"),
            "{text}"
        );
        assert_eq!(crate::application::classify_error(&later), code);
        let diagnostic = crate::engine::diagnostics::Diagnostic::new(
            crate::engine::diagnostics::DiagnosticCode::RecoveryRequired,
            crate::engine::diagnostics::DiagnosticPhase::Publication,
        );
        let recovery = check_reported(anyhow::Error::new(diagnostic), true);
        assert!(message(&recovery).contains("interrupted file change needs recovery"));
    }

    #[test]
    fn missing_compatible_requirement_has_one_typed_explanation_without_changing_machine_facts() {
        use crate::engine::{diagnostics::*, providers::CatalogError};
        let mut diagnostic = Diagnostic::new(
            DiagnosticCode::DependencyResolutionRequired,
            DiagnosticPhase::Preparation,
        );
        diagnostic.object =
            Some("required modrinth:Child001 from modrinth:Parent01@Version1".into());
        diagnostic.expected =
            Some("Minecraft 1.21.1; loader neoforge; releases stable-and-beta".into());
        diagnostic.observed = Some("no-compatible-selection".into());
        diagnostic.required_dependency = Some(RequiredDependencyLookup {
            required: "modrinth:Child001".into(),
            from: "modrinth:Parent01@Version1".into(),
            game_versions: vec!["1.21.1".into()],
            loader: "neoforge".into(),
            releases: "stable-and-beta".into(),
        });
        let machine = serde_json::to_value(&diagnostic).unwrap();
        let error = lookup_context(
            anyhow::Error::new(CatalogError::NoCompatibleSelection)
                .context(diagnostic.clone())
                .context("Some dependency checks could not finish; no complete update proposal is available"),
            "Could not resolve the requested dependencies".into(),
            false,
        );
        let code = crate::application::classify_error(&error);
        let text = message(&error);
        assert_eq!(
            text,
            "Could not resolve dependencies: a required dependency has no compatible version\n\nRequired: modrinth:Child001\n    From: modrinth:Parent01@Version1\n    Expected: 1.21.1 | NeoForge | stable + beta\n    Received: None compatible"
        );
        assert_eq!(
            serde_json::to_value(error.downcast_ref::<Diagnostic>().unwrap()).unwrap(),
            machine
        );
        assert_eq!(crate::application::classify_error(&error), code);

        let later = error.context("Terminal restoration failed after the dependency lookup");
        assert!(
            message(&later).contains("Terminal restoration failed after the dependency lookup"),
            "{}",
            message(&later)
        );
        assert_eq!(crate::application::classify_error(&later), code);
        let rewrapped = lookup_context(later, "Another dependency lookup failed".into(), false);
        assert!(
            message(&rewrapped).contains("Terminal restoration failed after the dependency lookup")
        );
        assert_eq!(crate::application::classify_error(&rewrapped), code);

        let independent = lookup_context(
            anyhow::Error::new(CatalogError::NoCompatibleSelection).context(diagnostic.clone()),
            "Could not resolve the requested dependencies".into(),
            true,
        );
        assert!(message(&independent).contains("Required: modrinth:Child001"));
        assert!(message(&independent).contains("cannot be skipped with --continue-independent"));
        let mut retirement = diagnostic.clone();
        retirement.runtime_failures.push(RuntimeFailure {
            phase: RuntimeFailurePhase::Retirement,
            code: "panicked".into(),
        });
        let retirement =
            anyhow::Error::new(CatalogError::NoCompatibleSelection).context(retirement);
        let retirement_code = crate::application::classify_error(&retirement);
        assert_eq!(retirement_code, crate::application::EmpackExitCode::General);
        let retirement = lookup_context(
            retirement,
            "Could not resolve the requested dependencies".into(),
            false,
        );
        let text = message(&retirement);
        assert!(
            text.contains("Worker retirement failure: panicked"),
            "{text}"
        );
        assert!(!text.contains("Received: None compatible"), "{text}");
        assert_eq!(
            crate::application::classify_error(&retirement),
            retirement_code
        );

        let timeout = anyhow::Error::new(CatalogError::Deadline)
            .context(diagnostic.clone())
            .context("Exact provider request timed out");
        assert!(message(&timeout).contains("Exact provider request timed out"));
        assert!(!message(&timeout).contains("Received: None compatible"));
        diagnostic.recovery = RecoveryClassification::Required;
        let uncertain = anyhow::Error::new(CatalogError::NoCompatibleSelection).context(diagnostic);
        assert!(message(&uncertain).contains("Recovery is required before retrying"));
    }

    #[test]
    fn typed_diagnostics_keep_the_cause_and_recovery_without_debug_names() {
        use crate::engine::diagnostics::{
            Diagnostic, DiagnosticCode, DiagnosticPhase, RecoveryClassification,
        };
        let mut diagnostic = Diagnostic::new(
            DiagnosticCode::RuntimeRecoveryRequired,
            DiagnosticPhase::Execution,
        );
        diagnostic.recovery = RecoveryClassification::Required;
        diagnostic.object = Some("runtime\u{202e}record".into());
        let error = anyhow::Error::new(crate::application::process_runtime::Interrupted)
            .context("Runtime retired, but ownership cleanup failed")
            .context(diagnostic.clone());
        let before = serde_json::to_value(&diagnostic).unwrap();
        let text = message(&error);
        assert!(
            text.contains("Runtime retired, but ownership cleanup failed\nOperation interrupted"),
            "{text}"
        );
        assert!(text.contains("Runtime ownership needs recovery (while running the operation)"));
        assert!(text.contains("Recovery is required before retrying."));
        assert!(!text.contains("RuntimeRecoveryRequired"));
        assert!(!text.contains('\u{202e}'));
        assert_eq!(
            crate::application::classify_error(&error),
            crate::application::EmpackExitCode::General
        );
        assert_eq!(
            serde_json::to_value(error.downcast_ref::<Diagnostic>().unwrap()).unwrap(),
            before
        );
    }

    #[test]
    fn a_runtime_failure_does_not_claim_that_nothing_ran() {
        use crate::engine::diagnostics::{
            Diagnostic, DiagnosticCode, DiagnosticPhase, RecoveryClassification,
        };
        let mut diagnostic =
            Diagnostic::new(DiagnosticCode::OperationFailed, DiagnosticPhase::Execution);
        diagnostic.recovery = RecoveryClassification::NotPublished;
        let error = anyhow::anyhow!("terminal restoration failed")
            .context("Instance launch failed")
            .context(diagnostic);
        assert_eq!(
            message(&error),
            "Operation failed (while running the operation)\nInstance launch failed\nterminal restoration failed"
        );
    }

    #[test]
    fn recovery_instructions_keep_the_failure_and_exact_directory_selections() {
        let root = std::env::temp_dir();
        let location = crate::engine::publication::RecoveryLocation {
            project: root.join("pack 日本"),
            state: root.join("saved operations"),
        };
        let error = super::super::recovery_guidance::annotate(
            location.attach(anyhow::anyhow!("could not complete file changes")),
        );
        let text = message(&error);
        assert!(text.ends_with("could not complete file changes"), "{text}");
        assert!(text.contains("Recovery inspection ("));
        assert!(text.contains("recover inspect"));
        assert!(text.contains("pack 日本"));
        assert!(text.contains("saved operations"));
        assert_eq!(
            error
                .downcast_ref::<crate::engine::publication::RecoveryLocation>()
                .unwrap()
                .project,
            location.project
        );
    }

    fn report(reason: FileConflict, existing: bool) -> InstanceConflicts {
        InstanceConflicts {
            action: InstanceAction::Repair,
            authenticated_release: false,
            files: vec![InstanceConflict {
                path: ".minecraft/config/my settings.json".into(),
                destination: "config/my settings.json".into(),
                reason,
                existing_file: existing,
                incoming_policy: Some(FilePolicy::Managed),
            }],
        }
    }
    #[test]
    fn managed_edit_explains_choices_with_release_relative_arguments_and_context() {
        let error = anyhow::Error::new(report(FileConflict::ModifiedManagedFile, true))
            .context("Preparing the selected release");
        let text = message(&error);
        assert!(
            text.starts_with(
                "Preparing the selected release\nInstance has unresolved file conflicts"
            )
        );
        assert!(text.contains("For instance repair"));
        assert!(text.contains(
            ".minecraft/config/my settings.json: A pack-managed file has local changes."
        ));
        assert!(text.contains("--preserve='config/my settings.json'"));
        assert!(text.contains("--replace='config/my settings.json'"));
        assert!(text.contains("--merge='config/my settings.json=FILE'"));
        assert!(!text.contains("--preserve='.minecraft/"));
        assert!(!text.contains("ModifiedManagedFile"));
    }
    #[test]
    fn absent_former_seed_only_offers_creation_and_ownership_adoption() {
        let text = message(&report(FileConflict::SeedOwnership, false).into());
        assert!(text.contains("previously user-owned file"));
        assert!(text.contains("--replace="));
        assert!(text.contains("Create the release file; empack will manage it"));
        assert!(!text.contains("--preserve="));
        assert!(!text.contains("--merge="));
    }
    #[test]
    fn directory_removal_and_unrenderable_paths_do_not_get_unsafe_choices() {
        let text = message(&report(FileConflict::WrongKind, false).into());
        assert!(text.contains("Move the blocking directory to a safe location"));
        assert!(!text.contains("--replace="));
        let mut removed = report(FileConflict::ModifiedManagedFile, true);
        removed.files[0].incoming_policy = None;
        let text = message(&removed.into());
        assert!(text.contains("Keep your file outside the release"));
        assert!(text.contains("Remove your edited file"));
        assert!(!text.contains("--merge="));
        let mut unsafe_path = report(FileConflict::UnownedDestination, true);
        unsafe_path.files[0].destination = "config/\u{202e}hidden.json".into();
        let text = message(&unsafe_path.into());
        assert!(text.contains("cannot be shown as safe shell arguments"));
        assert!(!text.contains("--preserve="));
        assert!(!text.contains("--replace="));
        assert!(!text.contains("--merge="));
    }
    #[test]
    fn authenticated_application_names_update_without_suggesting_launch_flags() {
        let mut conflict = report(FileConflict::SeedOwnership, true);
        conflict.action = InstanceAction::Apply;
        conflict.authenticated_release = true;
        let text = message(&conflict.into());
        assert!(text.contains("For instance update"));
        assert!(!text.contains("instance launch --"));
    }
}
