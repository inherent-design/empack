//! Human findings project typed assessment facts; machine fields remain unchanged.
use crate::application::labels::release_preference as preference;
use crate::engine::providers::{
    AssessmentCategory, DependencyAssessment, ObservedVersion, UpdateAssessment, UpdateReason,
};
use crate::{
    application::session::Session, display::providers::StatusTone, terminal::display_line,
};

enum Line {
    Text(String),
    Header(&'static str, String, StatusTone),
}
impl Line {
    #[cfg(test)]
    fn plain(&self) -> String {
        match self {
            Self::Text(value) => value.clone(),
            Self::Header(label, name, _) => format!("{label} {name}"),
        }
    }
}

pub(super) fn show_findings(
    session: &dyn Session,
    report: &UpdateAssessment,
    details: bool,
    held: bool,
) {
    for line in findings(report, details, held) {
        let status = session.display().status();
        match line {
            Line::Text(value) => status.message(&value),
            Line::Header(label, name, tone) => status.labelled(label, &name, tone),
        }
    }
}
#[cfg(test)]
fn render_findings(report: &UpdateAssessment, details: bool) -> String {
    render_with_held(report, details, false)
}
#[cfg(test)]
fn render_with_held(report: &UpdateAssessment, details: bool, held: bool) -> String {
    findings(report, details, held)
        .iter()
        .map(Line::plain)
        .collect::<Vec<_>>()
        .join("\n")
}
fn routine_hold(row: &DependencyAssessment) -> bool {
    row.category() == AssessmentCategory::Held
        && row.diagnostic.is_none()
        && row.reasons.is_empty()
        && row
            .current
            .as_ref()
            .zip(row.permitted.as_ref())
            .is_some_and(|(a, b)| a.same_selection(b))
}
fn heading(row: &DependencyAssessment) -> (&'static str, StatusTone) {
    use StatusTone::*;
    if lookup_failed(row) {
        return ("FAILED", Error);
    }
    if row.reasons.iter().any(|reason| {
        matches!(
            reason,
            UpdateReason::IncompleteDependencyEvidence | UpdateReason::IncompleteRootAssessment
        )
    }) {
        return ("INCOMPLETE", Warning);
    }
    match row.category() {
        AssessmentCategory::ChangeAvailable if row.selects_earlier_publication() => {
            ("CHANGE", Warning)
        }
        AssessmentCategory::ChangeAvailable => ("UPDATE", Success),
        AssessmentCategory::Held => ("HELD", if routine_hold(row) { Muted } else { Warning }),
        AssessmentCategory::Unknown
            if row.reasons.contains(&UpdateReason::NotAssessedAfterFailure) =>
        {
            ("NOT CHECKED", Muted)
        }
        AssessmentCategory::Unknown => ("INCOMPLETE", Warning),
        AssessmentCategory::Manual => ("MANUAL", Muted),
        AssessmentCategory::Unavailable => ("UNAVAILABLE", Warning),
        AssessmentCategory::Conflicted => ("BLOCKED", Error),
    }
}
fn lookup_failed(row: &DependencyAssessment) -> bool {
    row.reasons.iter().any(|reason| {
        matches!(
            reason,
            UpdateReason::Deadline
                | UpdateReason::Unauthorized
                | UpdateReason::NotFound
                | UpdateReason::RateLimited
                | UpdateReason::InvalidEvidence
                | UpdateReason::ProviderUnavailable
                | UpdateReason::CatalogLimit
        )
    })
}
fn findings(report: &UpdateAssessment, details: bool, held: bool) -> Vec<Line> {
    if report.dependencies.is_empty()
        && report.scope.roots.is_empty()
        && report.is_complete()
        && report.joint.declared_incompatibilities.is_empty()
    {
        return vec![Line::Text("No dependencies to check.".into())];
    }
    let completed = report
        .dependencies
        .iter()
        .filter(|row| row.catalog_complete)
        .count();
    let mut out = vec![Line::Text(if completed != report.scope.roots.len() {
        format!(
            "Completed {completed} of {} provider version checks",
            report.scope.roots.len()
        )
    } else {
        format!(
            "Checked {} provider {}",
            report.scope.roots.len(),
            if report.scope.roots.len() == 1 {
                "dependency"
            } else {
                "dependencies"
            }
        )
    })];
    let mut counts = std::collections::BTreeMap::new();
    for row in &report.dependencies {
        *counts.entry(heading(row).0).or_insert(0usize) += 1;
    }
    out.push(Line::Text(String::new()));
    out.push(Line::Text("Version checks:".into()));
    for (key, label) in [
        (
            "UPDATE",
            if report.is_complete() {
                "Updates"
            } else {
                "Potential updates"
            },
        ),
        ("CHANGE", "Older selections"),
        ("HELD", "Held"),
        ("FAILED", "Failed"),
        ("INCOMPLETE", "Incomplete"),
        ("NOT CHECKED", "Not checked"),
        ("MANUAL", "Manual"),
        ("BLOCKED", "Blocked"),
        ("UNAVAILABLE", "Unavailable"),
    ] {
        if let Some(count) = counts.get(key) {
            out.push(Line::Text(format!("    {label:<18} {count}")));
        }
    }
    let specific = report.scope.kind != "all-author-roots" && report.scope.roots.len() == 1;
    for row in &report.dependencies {
        if (routine_hold(row) && !held)
            || (row.category() == AssessmentCategory::Manual && !details && !specific)
        {
            continue;
        }
        out.push(Line::Text(String::new()));
        let (label, tone) = heading(row);
        let name = if row.name.is_empty() {
            &row.key
        } else {
            &row.name
        };
        out.push(Line::Header(label, display_line(name).into_owned(), tone));
        out.push(Line::Text(format!("    Reason: {}", reason(row))));
        if row.current.is_some() {
            out.push(Line::Text(format!(
                "    Current: {}",
                version(current(row))
            )));
        }
        if let Some(value) = &row.permitted
            && !lookup_failed(row)
            && row
                .current
                .as_ref()
                .is_none_or(|current| !current.same_selection(value))
        {
            out.push(Line::Text(format!(
                "    Selected: {}",
                version(Some(value))
            )));
        }
        if let Some(value) = &row.compatible
            && row.catalog_complete
            && !lookup_failed(row)
            && row
                .permitted
                .as_ref()
                .is_none_or(|selected| !selected.same_selection(value))
        {
            out.push(Line::Text(format!("    Latest: {}", version(Some(value)))));
        }
        if let Some(value) = &row.upstream
            && row.catalog_complete
            && !lookup_failed(row)
            && row
                .compatible
                .as_ref()
                .or(row.permitted.as_ref())
                .is_none_or(|selected| !selected.same_selection(value))
        {
            out.push(Line::Text(format!(
                "    Latest (all): {}",
                version(Some(value))
            )));
        }
        out.push(Line::Text(format!("    ID: {}", display_line(&row.key))));
        let version_label = if row
            .current
            .as_ref()
            .zip(row.permitted.as_ref())
            .is_some_and(|(current, selected)| !current.same_selection(selected))
        {
            "Selected version URL"
        } else {
            "Version URL"
        };
        for (label, value) in [
            ("Project page", &row.project_page),
            (version_label, &row.version_page),
        ] {
            if let Some(value) = value {
                out.push(Line::Text(format!("    {label}: {}", display_line(value))));
            }
        }
        if (!details && row.selects_earlier_publication())
            || (details
                && (row.release_policy != report.release_policy
                    || row.release_policy_source != "project-default"))
        {
            let origin = match row.release_policy_source {
                "operation-override" => "this command",
                "dependency" => "dependency setting",
                "project-default" => "pack setting",
                value => value,
            };
            out.push(Line::Text(format!(
                "    Version preference: {} ({})",
                preference(row.release_policy),
                display_line(origin)
            )));
        }
    }
    if !report.joint.declared_incompatibilities.is_empty() {
        out.push(Line::Text(String::new()));
        out.push(Line::Text("Declared incompatibilities:".into()));
        for pair in &report.joint.declared_incompatibilities {
            out.push(Line::Text(format!(
                "    {} conflicts with {}",
                version(Some(&pair.from)),
                version(Some(&pair.target))
            )));
        }
    }
    if details {
        out.push(Line::Text(String::new()));
        out.push(Line::Text("Check details:".into()));
        out.push(Line::Text(format!(
            "    Version preference: {}",
            preference(report.release_policy)
        )));
        out.push(Line::Text(format!(
            "    Required dependencies: {}",
            match report.joint.state {
                "validated" => "checked",
                "not-applicable" => "not applicable",
                _ => "incomplete",
            }
        )));
        out.push(Line::Text(format!(
            "    Declared incompatibilities: {}",
            if report.joint.declarations_complete {
                if report.joint.declared_incompatibilities.is_empty() {
                    "none found"
                } else {
                    "see above"
                }
            } else if report.joint.state == "not-applicable" {
                "not checked"
            } else {
                "incomplete"
            }
        )));
        out.push(Line::Text(format!(
            "    Checked at: {}",
            display_line(&report.observed_at)
        )));
        if !report.joint.blocking_roots.is_empty() {
            out.push(Line::Text(format!(
                "    Dependencies needing attention: {}",
                display_line(&report.joint.blocking_roots.join(", "))
            )));
        }
    }
    out
}
fn current(row: &DependencyAssessment) -> Option<&ObservedVersion> {
    row.current.as_ref()
}
fn short(value: Option<&ObservedVersion>) -> std::borrow::Cow<'_, str> {
    display_line(value.map_or("not recorded", |value| {
        value.version.as_deref().unwrap_or(&value.selection)
    }))
}
fn version(value: Option<&ObservedVersion>) -> String {
    let label = value.map_or_else(
        || "not recorded".into(),
        |value| {
            let identity = format!("{}:{}@{}", value.provider, value.project, value.selection);
            value
                .version
                .as_ref()
                .map_or_else(|| identity.clone(), |label| format!("{label} ({identity})"))
        },
    );
    display_line(&label).into_owned()
}
fn reason(row: &DependencyAssessment) -> String {
    if let Some(value) = &row.diagnostic {
        return display_line(value).into_owned();
    }
    if row.reasons.contains(&UpdateReason::Pinned) {
        return format!("Pinned at {}", short(current(row)));
    }
    if let Some(reason) = row
        .reasons
        .iter()
        .find(|reason| !matches!(reason, UpdateReason::ManualSource))
    {
        return explanation(reason).into();
    }
    match row.category() {
        AssessmentCategory::Held => "Same version".into(),
        AssessmentCategory::ChangeAvailable if row.selects_earlier_publication() => {
            "Your settings select an older publication".into()
        }
        AssessmentCategory::ChangeAvailable => format!(
            "{} selected by your settings",
            short(row.permitted.as_ref())
        ),
        AssessmentCategory::Manual => "No provider version check for this source".into(),
        AssessmentCategory::Unknown => "The version check is incomplete".into(),
        AssessmentCategory::Unavailable => "No version matches this pack's settings".into(),
        AssessmentCategory::Conflicted => "Required dependency checks could not finish".into(),
    }
}
fn explanation(reason: &UpdateReason) -> &'static str {
    match reason {
        UpdateReason::Pinned => "The version is pinned in your pack.",
        UpdateReason::ManualSource => "This file has no provider update check.",
        UpdateReason::UnresolvedSource => "The source of this dependency is unresolved.",
        UpdateReason::NoCompatibleSelection => {
            "No version was found for this Minecraft and loader."
        }
        UpdateReason::ReleasePolicy => "No version matches your release preference.",
        UpdateReason::CatalogLimit => "The available-version check reached its limit.",
        UpdateReason::Deadline => "The update check ran out of time.",
        UpdateReason::Unauthorized => "The provider denied access; check its access requirements.",
        UpdateReason::NotFound => "The provider could not find the requested project or version.",
        UpdateReason::RateLimited => "The provider is limiting requests; try again later.",
        UpdateReason::InvalidEvidence => "The provider returned invalid version information.",
        UpdateReason::ProviderUnavailable => "The provider could not be reached.",
        UpdateReason::NotAssessedAfterFailure => "An earlier failure stopped the remaining checks.",
        UpdateReason::IncompleteDependencyEvidence => {
            "Some required-dependency information could not be checked."
        }
        UpdateReason::DependencyConflict => "The selected versions have conflicting requirements.",
        UpdateReason::IncompleteRootAssessment => "Some dependency checks are incomplete.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::providers::{AssessmentScope, JointAssessment};

    fn observed(selection: &str, label: Option<&str>) -> ObservedVersion {
        ObservedVersion {
            provider: "modrinth",
            project: "ProjectA".into(),
            selection: selection.into(),
            version: label.map(str::to_owned),
            published_at: None,
            channel: None,
        }
    }
    fn row() -> DependencyAssessment {
        DependencyAssessment {
            release_policy: "prefer-stable",
            release_policy_source: "project-default",
            compatible_matches_release_policy: Some(true),
            key: "c2me-fabric".into(),
            name: "C2ME".into(),
            project_page: None,
            version_page: None,
            current: Some(observed("VersionA", Some("0.4.0-alpha.0.30+1.21.1"))),
            permitted: Some(observed("VersionA", Some("0.4.0-alpha.0.30+1.21.1"))),
            compatible: Some(observed("VersionA", Some("0.4.0-alpha.0.30+1.21.1"))),
            upstream: None,
            state: "pinned",
            catalog_complete: true,
            observed_records: Some(12),
            diagnostic: None,
            provider_problem: None,
            reasons: vec![UpdateReason::Pinned],
        }
    }
    fn report(rows: Vec<DependencyAssessment>) -> UpdateAssessment {
        UpdateAssessment {
            schema: 2,
            observed_at: "2026-11-12T08:32:58.816491Z".into(),
            release_policy: "prefer-stable",
            scope: AssessmentScope {
                kind: "selected-author-roots",
                roots: rows.iter().map(|r| r.key.clone()).collect(),
                total_roots: 272,
                retained_inventory: 275,
            },
            dependencies: rows,
            joint: JointAssessment {
                scope: "provider-dependency-closure",
                state: "validated",
                declarations_complete: true,
                selections: vec![],
                reasons: vec![],
                blocking_roots: vec![],
                declared_incompatibilities: vec![],
            },
        }
    }
    #[test]
    fn details_do_not_expand_routine_holds_but_explicit_held_does() {
        let mut unchanged = row();
        unchanged.reasons.clear();
        unchanged.state = "unchanged";
        let mut report = report(vec![unchanged]);
        // update --all supplies a selected provider subset internally, even for one item.
        report.scope.kind = "selected-author-roots";
        let machine = serde_json::to_value(&report).unwrap();
        for details in [false, true] {
            let hidden = render_with_held(&report, details, false);
            assert!(hidden.contains("Held"));
            assert!(!hidden.contains("HELD C2ME"), "{hidden}");
            let shown = render_with_held(&report, details, true);
            assert!(
                shown.contains("HELD C2ME\n    Reason: Same version"),
                "{shown}"
            );
            assert!(matches!(
                heading(&report.dependencies[0]),
                ("HELD", StatusTone::Muted)
            ));
            assert_eq!(serde_json::to_value(&report).unwrap(), machine);
        }
        report.dependencies[0].reasons.push(UpdateReason::Pinned);
        let pinned = render_with_held(&report, false, false);
        assert!(pinned.contains("HELD C2ME\n    Reason: Pinned"), "{pinned}");
        assert!(matches!(
            heading(&report.dependencies[0]),
            ("HELD", StatusTone::Warning)
        ));
    }
    #[test]
    fn failed_lookup_is_visible_without_presenting_saved_choices_as_new_results() {
        let mut failed = row();
        failed.catalog_complete = false;
        failed.reasons = vec![UpdateReason::Deadline];
        // Previously observed selections can remain useful machine evidence after a failure.
        failed.permitted = Some(observed("VersionB", Some("cached candidate")));
        failed.compatible = failed.permitted.clone();
        failed.upstream = Some(observed("VersionC", Some("cached upstream")));
        let mut report = report(vec![failed]);
        report.scope.kind = "all-author-roots";
        let machine = serde_json::to_value(&report).unwrap();
        for details in [false, true] {
            let text = render_with_held(&report, details, false);
            assert!(text.contains("FAILED C2ME"), "{text}");
            assert!(text.contains("ran out of time"), "{text}");
            assert!(
                !text.contains("HELD C2ME") && !text.contains("UPDATE C2ME"),
                "{text}"
            );
            assert!(
                !text.contains("    Selected:") && !text.contains("    Latest"),
                "{text}"
            );
            assert_eq!(serde_json::to_value(&report).unwrap(), machine);
        }
    }
    #[test]
    fn earlier_preferred_artifacts_use_publication_time_not_version_labels() {
        for (current_date, permitted_date, earlier) in [
            (
                Some("2026-12-03T00:00:00Z"),
                Some("2026-12-02T00:00:00Z"),
                true,
            ),
            (
                Some("2026-12-02T00:00:00+05:00"),
                Some("2026-12-01T23:00:00Z"),
                false,
            ),
            (None, Some("2026-12-02T00:00:00Z"), false),
            (Some("not a date"), Some("2026-12-02T00:00:00Z"), false),
        ] {
            let mut candidate = row();
            candidate.reasons.clear();
            candidate.state = "available";
            candidate.current = Some(observed("VersionA", Some("0.1")));
            candidate.permitted = Some(observed("VersionB", Some("99.0")));
            candidate.current.as_mut().unwrap().published_at = current_date.map(str::to_owned);
            candidate.permitted.as_mut().unwrap().published_at = permitted_date.map(str::to_owned);
            candidate.current.as_mut().unwrap().channel = Some("beta");
            candidate.permitted.as_mut().unwrap().channel = Some("release");
            candidate.compatible = candidate.current.clone();
            candidate.compatible_matches_release_policy = Some(false);
            let report = report(vec![candidate]);
            let before = serde_json::to_value(&report).unwrap();
            let output = render_findings(&report, false);
            assert_eq!(
                output.contains("Your settings select an older publication"),
                earlier,
                "{output}"
            );
            assert_eq!(output.contains("CHANGE "), earlier, "{output}");
            assert_eq!(output.contains("Older selections   1"), earlier, "{output}");
            assert_eq!(output.contains("UPDATE "), !earlier, "{output}");
            if earlier {
                assert!(output.contains("Version preference:"), "{output}");
            }
            assert!(
                output.contains("Current: 0.1 (modrinth:ProjectA@VersionA)"),
                "{output}"
            );
            assert!(
                output.contains("Selected: 99.0 (modrinth:ProjectA@VersionB)"),
                "{output}"
            );
            assert_eq!(serde_json::to_value(&report).unwrap(), before);
        }
    }

    #[test]
    fn pinned_alternative_summary_counts_exact_selections_not_equal_labels() {
        let mut held = row();
        held.current.as_mut().unwrap().version = Some("same label".into());
        held.permitted.as_mut().unwrap().version = Some("same label".into());
        held.compatible = Some(observed("VersionB", Some("same label")));
        let report = report(vec![held]);
        let before = serde_json::to_value(&report).unwrap();
        let details = render_findings(&report, true);
        assert!(details.contains("modrinth:ProjectA@VersionA"));
        assert!(details.contains("modrinth:ProjectA@VersionB"));
        assert_eq!(before["summary"]["held"], 1);
        assert_eq!(before["summary"]["change_available"], 0);
        let plain = render_findings(&report, false);
        assert!(
            plain.contains("Latest: same label (modrinth:ProjectA@VersionB)"),
            "{plain}"
        );
        assert_eq!(serde_json::to_value(&report).unwrap(), before);
    }

    #[test]
    fn selected_pin_has_a_concise_complete_answer() {
        let report = report(vec![row()]);
        assert_eq!(
            render_findings(&report, false),
            "Checked 1 provider dependency\n\nVersion checks:\n    Held               1\n\nHELD C2ME\n    Reason: Pinned at 0.4.0-alpha.0.30+1.21.1\n    Current: 0.4.0-alpha.0.30+1.21.1 (modrinth:ProjectA@VersionA)\n    ID: c2me-fabric"
        );
        let machine = serde_json::to_value(&report).unwrap();
        assert_eq!(machine["schema"], 2);
        assert_eq!(machine["complete"], true);
        assert_eq!(machine["scope"]["kind"], "selected-author-roots");
        assert_eq!(machine["summary"]["held"], 1);
        assert!(machine["joint"].get("candidate_compatibility").is_none());
    }
    #[test]
    fn partial_results_keep_available_updates_and_actionable_failures_visible() {
        let mut update = row();
        update.key = "menu".into();
        update.reasons.clear();
        update.state = "available";
        update.current = Some(observed("VersionA", Some("1.0")));
        update.permitted = Some(observed("VersionB", Some("2.0")));
        let mut broken = row();
        broken.key = "broken".into();
        broken.catalog_complete = false;
        broken.state = "invalid-evidence";
        broken.reasons = vec![UpdateReason::InvalidEvidence];
        broken.diagnostic = Some("Invalid provider field files in broken".into());
        let output = render_findings(&report(vec![update, broken]), false);
        assert!(output.starts_with("Completed 1 of 2 provider version checks"));
        assert!(output.contains("Potential updates  1"));
        assert!(output.contains("Failed             1"));
        assert!(output.contains("UPDATE C2ME\n    Reason: 2.0 selected by your settings"));
        assert!(output.contains("ID: menu"));
        assert!(output.contains("FAILED C2ME\n    Reason: Invalid provider field files in broken"));
        assert!(output.contains("ID: broken"));
        assert!(!output.contains("Test updates in Minecraft"));
        assert!(!output.contains("Call with --details"));
    }
    #[test]
    fn details_retain_exact_identity_without_repeating_default_bookkeeping() {
        let mut report = report(vec![row()]);
        let output = render_findings(&report, true);
        assert!(output.contains("Current: 0.4.0-alpha.0.30+1.21.1 (modrinth:ProjectA@VersionA)"));
        assert!(output.contains("Required dependencies: checked"));
        assert!(output.contains("Declared incompatibilities: none found"));
        assert_eq!(output.matches("Version preference:").count(), 1);
        assert!(output.ends_with(&format!("Checked at: {}", report.observed_at)));
        assert!(!output.contains("test changes in Minecraft"));
        assert!(!output.contains("Call with --details"));
        assert!(!render_findings(&report, false).contains(&report.observed_at));
        // Optional producer facts stay absent; presentation must not borrow
        // a current label from another observation with the same identity.
        report.dependencies[0].current.as_mut().unwrap().version = None;
        let before = serde_json::to_value(&report).unwrap();
        let partial = render_findings(&report, true);
        assert!(partial.contains("Current: modrinth:ProjectA@VersionA"));
        assert!(!partial.contains("Current: 0.4.0"));
        assert!(before["dependencies"][0]["current"]["version"].is_null());
        assert_eq!(serde_json::to_value(&report).unwrap(), before);
        for (source, label) in [
            ("operation-override", "this command"),
            ("dependency", "dependency setting"),
        ] {
            report.dependencies[0].release_policy_source = source;
            let output = render_findings(&report, true);
            assert!(output.contains(&format!("({label})")), "{output}");
            assert!(!output.contains("operation-override"));
        }
    }
    #[test]
    fn no_dependencies_is_a_short_noop() {
        let mut report = report(vec![]);
        report.scope.total_roots = 0;
        assert_eq!(render_findings(&report, false), "No dependencies to check.");
    }

    #[test]
    fn external_labels_cannot_add_report_lines_or_terminal_controls() {
        let mut dependency = row();
        dependency.name = "日本\nfalse heading".into();
        let label = "1.0\nfalse update\u{202e}";
        dependency.current.as_mut().unwrap().version = Some(label.into());
        dependency.permitted.as_mut().unwrap().version = Some(label.into());
        dependency.diagnostic = Some("provider note\nfalse action\u{1b}[2J".into());
        let report = report(vec![dependency]);
        let before = serde_json::to_value(&report).unwrap();
        for details in [false, true] {
            let output = render_findings(&report, details);
            assert!(output.contains("1.0\\nfalse update\\u{202e}"), "{output}");
            assert!(
                output.contains("provider note\\nfalse action\\u{1b}[2J"),
                "{output}"
            );
            assert!(!output.contains("\nfalse"));
            assert!(!output.contains('\u{1b}'));
            assert!(!output.contains('\u{202e}'));
            if details {
                assert!(output.contains("HELD 日本\\nfalse heading"));
            }
        }
        assert_eq!(serde_json::to_value(&report).unwrap(), before);
        assert_eq!(before["dependencies"][0]["permitted"]["version"], label);
    }
}
