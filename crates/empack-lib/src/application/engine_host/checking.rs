//! Present the engine's read-only check report before returning its original typed failure.
use super::*;
use crate::{
    application::cli::CheckArgs,
    engine::{
        checking::{CheckReport, CheckRequest, CheckScope, CheckState, check_project},
        providers::{ClosureLimits, ProviderCatalog},
        publication::RecoveryReader,
    },
    networking::rate_budget::HostBudgetRegistry,
    terminal::display_line,
};
use std::sync::Arc;

pub(in crate::application) async fn check(session: &dyn Session, options: CheckArgs) -> Result<()> {
    let catalog = ProviderCatalog::new(
        session
            .config()
            .app_config()
            .curseforge_api_client_key
            .clone(),
        Arc::new(HostBudgetRegistry::new()),
    )?;
    check_with_catalog(session, options, catalog).await
}
async fn check_with_catalog(
    session: &dyn Session,
    mut options: CheckArgs,
    catalog: ProviderCatalog,
) -> Result<()> {
    options.details = (options.details || session.config().app_config().details)
        && !session.config().app_config().no_details;
    ensure!(
        !(options.documents && options.online),
        "Choose --documents or --online, not both"
    );
    ensure!(
        !(options.json && options.details),
        "Choose --json or --details, not both"
    );
    let (invocation, project) = project_path(session)?;
    let mut providers = ClosureLimits::default();
    providers.selection.catalog.deadline =
        Duration::from_secs(session.config().app_config().net_timeout);
    let request = CheckRequest {
        project,
        state: state_root(session.config().app_config(), &invocation)?,
        scope: if options.documents {
            CheckScope::Documents
        } else if options.online {
            CheckScope::Online
        } else {
            CheckScope::Recorded
        },
        files: SnapshotLimits::default(),
        providers,
    };
    let outcome = scoped_with_feedback(
        session,
        ResourceGovernor::new(ResourceRequest {
            jobs: 1,
            memory_bytes: 512 << 20,
            open_files: 64,
            scratch_bytes: 0,
        }),
        options.quiet,
        move |mut scope| async move { check_project(&mut scope, request, &catalog).await },
    )
    .await?;
    session.display().status().message(&if options.json {
        crate::terminal::json_text(&outcome.report)?
    } else {
        render(&outcome.report, options.details)
    });
    if options.json {
        outcome.result
    } else {
        outcome
            .result
            .map_err(|error| crate::application::diagnostics::check_reported(error, false))
    }
}
fn render(report: &CheckReport, details: bool) -> String {
    let target = report.pack.as_deref().unwrap_or("Project");
    let mut lines = vec![
        format!(
            "{}: {}",
            display_line(target),
            if report.complete {
                "check passed"
            } else {
                "check failed"
            }
        ),
        format!(
            "Scope: {}",
            match report.scope {
                CheckScope::Documents => "author files and any present lock",
                CheckScope::Recorded => "recorded relationships and local content",
                CheckScope::Online => "recorded content and fresh exact provider metadata",
            }
        ),
    ];
    if report.verified_files > 0 || report.references > 0 {
        lines.push(format!(
            "Local files verified: {}; references not materialized: {}",
            report.verified_files, report.references
        ));
    }
    lines.extend(render_findings(&report.findings, details));
    lines.join("\n")
}
fn render_findings(
    findings: &[crate::engine::checking::CheckFinding],
    details: bool,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut hidden = 0;
    for finding in findings {
        if !details
            && (finding.state == CheckState::Passed
                || finding.state == CheckState::Reference
                || finding.state == CheckState::PlayerOwned)
        {
            hidden += 1;
            continue;
        }
        let label = match finding.state {
            CheckState::Passed => "Checked",
            CheckState::Failed => "Failed",
            CheckState::Unverified => "Not verified",
            CheckState::Reference => "Reference",
            CheckState::PlayerOwned => "Player-owned",
        };
        let mismatch = finding.diagnostic.as_ref().filter(|diagnostic| {
            matches!(
                diagnostic.code,
                crate::engine::diagnostics::DiagnosticCode::SizeMismatch
                    | crate::engine::diagnostics::DiagnosticCode::DigestMismatch
            ) && diagnostic.expected.is_some()
                && diagnostic.observed.is_some()
        });
        let subject = if details {
            None
        } else {
            mismatch.and_then(|diagnostic| diagnostic.object.as_deref())
        }
        .unwrap_or(&finding.subject);
        lines.push(format!("  {label}: {}", display_line(subject)));
        if let Some(diagnostic) = mismatch {
            lines.push(format!(
                "    Expected: {}",
                display_line(diagnostic.expected.as_deref().unwrap())
            ));
            lines.push(format!(
                "    Received: {}",
                display_line(diagnostic.observed.as_deref().unwrap())
            ));
        } else {
            for line in finding.message.lines() {
                lines.push(format!("    {}", display_line(line)));
            }
        }
    }
    if !details && hidden > 0 {
        lines.push("Use --details for more information.".into());
    }
    lines
}

pub(super) async fn instance_check(
    session: &dyn Session,
    mut options: crate::application::cli::InstanceCheckArgs,
) -> Result<()> {
    options.details = (options.details || session.config().app_config().details)
        && !session.config().app_config().no_details;
    ensure!(
        !(options.json && options.details),
        "Choose --json or --details, not both"
    );
    let (invocation, root) = project_path(session)?;
    let state = state_root(session.config().app_config(), &invocation)?;
    let check = scoped_with_feedback(
        session,
        ResourceGovernor::new(ResourceRequest {
            jobs: 1,
            memory_bytes: 512 << 20,
            open_files: 32,
            scratch_bytes: 0,
        }),
        options.quiet,
        move |mut scope| async move {
            crate::engine::instance::checking::check_scoped(
                &mut scope,
                root,
                RecoveryReader::new(state),
                SnapshotLimits::default(),
            )
            .await
        },
    )
    .await?;
    let report = &check.report;
    let text = if options.json {
        crate::terminal::json_text(report)?
    } else {
        let mut lines = vec![
            format!(
                "{}{}: {}",
                display_line(report.pack.as_deref().unwrap_or("Instance")),
                report
                    .version
                    .as_ref()
                    .map(|v| format!(" {}", display_line(v)))
                    .unwrap_or_default(),
                if report.complete {
                    "check passed"
                } else {
                    "check failed"
                }
            ),
            "Scope: completed release, saved ownership and local content".into(),
        ];
        if report.verified_files > 0 {
            lines.push(format!("Managed files verified: {}", report.verified_files));
        }
        if report.verified_overrides > 0 {
            lines.push(format!(
                "Local overrides verified: {}",
                report.verified_overrides
            ));
        }
        if report.player_owned_entries > 0 {
            lines.push(format!(
                "Player-owned seed/world entries: {}",
                report.player_owned_entries
            ));
        }
        lines.extend(render_findings(&report.findings, options.details));
        lines.join("\n")
    };
    session.display().status().message(&text);
    let result = check.map(|check| check.result).transpose().map(|_| ());
    if options.json {
        result
    } else {
        result.map_err(|error| crate::application::diagnostics::check_reported(error, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::checking::CheckFinding;
    #[test]
    fn check_output_leads_with_scope_and_failure_without_claiming_repairs() {
        let report = CheckReport {
            schema: 1,
            scope: CheckScope::Online,
            pack: Some("Pack 日本".into()),
            author_schema: Some(6),
            authoring: None,
            lock: "current",
            verified_files: 2,
            references: 1,
            complete: false,
            findings: vec![
                CheckFinding {
                    subject: "Authoring".into(),
                    state: CheckState::Passed,
                    required: true,
                    message: "Author files are valid".into(),
                    diagnostic: None,
                },
                CheckFinding {
                    subject: "menu".into(),
                    state: CheckState::Failed,
                    required: true,
                    message: "Required dependency is missing".into(),
                    diagnostic: None,
                },
            ],
        };
        assert_eq!(
            render(&report, false),
            "Pack 日本: check failed\nScope: recorded content and fresh exact provider metadata\nLocal files verified: 2; references not materialized: 1\n  Failed: menu\n    Required dependency is missing\nUse --details for more information."
        );
        assert!(render(&report, true).contains("  Checked: Authoring\n    Author files are valid"));
        assert!(!render(&report, true).contains("Use --details"));
        let mut report = report;
        let mut diagnostic = crate::engine::diagnostics::Diagnostic::new(
            crate::engine::diagnostics::DiagnosticCode::SizeMismatch,
            crate::engine::diagnostics::DiagnosticPhase::Verification,
        );
        diagnostic.object = Some("pack/resourcepacks/menu.zip".into());
        diagnostic.expected = Some("201 bytes".into());
        diagnostic.observed = Some("9 bytes".into());
        report.findings[1] = CheckFinding {
            subject: "menu / main / pack/resourcepacks/menu.zip".into(),
            state: CheckState::Failed,
            required: true,
            message: "Source size differs from lock: A file size does not match".into(),
            diagnostic: Some(diagnostic),
        };
        let machine = serde_json::to_value(&report).unwrap();
        let text = render(&report, false);
        assert_eq!(text.matches("pack/resourcepacks/menu.zip").count(), 1);
        assert!(
            text.contains("Expected: 201 bytes\n    Received: 9 bytes"),
            "{text}"
        );
        assert!(!text.contains("Source size differs from lock"));
        assert_eq!(serde_json::to_value(&report).unwrap(), machine);
    }
}
