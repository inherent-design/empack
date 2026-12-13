//! Discovery observations and a native proposal are different facts in one report.
use super::*;
use crate::application::engine_host::file_report::Change;
use crate::engine::{
    api::UpdatePreview,
    diagnostics::{Diagnostic, DiagnosticPhase},
    providers::{
        AssessmentScope, AssessmentSummary, DeclaredIncompatibility, DependencyAssessment,
        ObservedVersion, UpdateAssessment, UpdateReason,
    },
};
use serde::{Serialize, Serializer};

#[derive(Clone, Copy, Default)]
pub(in crate::application::engine_host) struct UpdateOutput {
    pub json: bool,
    pub details: bool,
    pub quiet: bool,
    pub held: bool,
    pub no_details: bool,
    pub explicit_selection: bool,
}
#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum ProposalState {
    Ready,
    Unchanged,
    Blocked,
    Incomplete,
    PartiallyReady,
}
#[derive(Serialize)]
struct PinChange {
    dependency: String,
    selection: String,
}
#[derive(Serialize)]
struct BlockedGroup {
    dependencies: Vec<String>,
    diagnostic: Diagnostic,
}

pub(in crate::application::engine_host) struct UpdatePreviewReport {
    pub(super) repeat_command: Option<String>,
    requested: Vec<String>,
    source_kinds: BTreeMap<String, &'static str>,
    observations: Option<UpdateAssessment>,
    state: ProposalState,
    selected: Vec<String>,
    changed: Vec<String>,
    pins: Vec<PinChange>,
    files: Vec<Change>,
    references: usize,
    blocked: Vec<BlockedGroup>,
    independence_unverified: Vec<String>,
    diagnostic: Option<Diagnostic>,
}
impl UpdatePreviewReport {
    fn effective_details(&self, output: UpdateOutput) -> bool {
        output.details
            || (!output.no_details
                && (self.diagnostic.is_some()
                    || !self.blocked.is_empty()
                    || self
                        .observations
                        .as_ref()
                        .is_some_and(|report| !report.is_complete())))
    }

    pub fn new(
        mut requested: Vec<String>,
        source_kinds: BTreeMap<String, &'static str>,
        observations: Option<UpdateAssessment>,
    ) -> Self {
        requested.sort();
        requested.dedup();
        Self {
            repeat_command: None,
            requested,
            source_kinds,
            observations,
            state: ProposalState::Incomplete,
            selected: vec![],
            changed: vec![],
            pins: vec![],
            files: vec![],
            references: 0,
            blocked: vec![],
            independence_unverified: vec![],
            diagnostic: None,
        }
    }
    pub fn empty() -> Self {
        let mut report = Self::new(vec![], Default::default(), None);
        report.state = ProposalState::Unchanged;
        report
    }
    pub fn failed(&mut self, error: &anyhow::Error) {
        if let Some(batch) = error.downcast_ref::<crate::engine::api::DependencyBatchIncomplete>() {
            self.set_batch(&batch.0);
        }
        let dependency_problem =
            error.downcast_ref::<crate::engine::providers::UnresolvedDependencies>();
        // A proven unsatisfied requirement blocks this selection even when the
        // closure is not complete. Missing evidence alone remains incomplete.
        let known_conflict = dependency_problem.is_some_and(|problem| problem.has_conflict());
        self.state = if self
            .observations
            .as_ref()
            .is_some_and(|report| !report.is_complete())
            && !known_conflict
        {
            ProposalState::Incomplete
        } else {
            ProposalState::Blocked
        };
        self.diagnostic = Some(Diagnostic::from_error(error, DiagnosticPhase::Preparation));
    }
    pub fn prepared(&mut self, view: &UpdatePreview) -> Result<()> {
        self.selected = view
            .selected
            .iter()
            .map(|key| key.as_str().to_owned())
            .collect();
        self.changed = view
            .changed_selections
            .iter()
            .map(|key| key.as_str().to_owned())
            .collect();
        self.references = view.references.len();
        self.pins = view
            .author_pin_changes
            .iter()
            .map(|(key, pin)| PinChange {
                dependency: key.as_str().to_owned(),
                selection: match pin {
                    empack_core::identity::PinSelector::ModrinthVersion(id) => id.to_string(),
                    empack_core::identity::PinSelector::CurseForgeFile(id) => id.to_string(),
                },
            })
            .collect();
        self.files = crate::application::engine_host::file_report::changes(&view.files)?;
        if let Some(batch) = &view.batch {
            self.set_batch(batch);
        }
        self.state = if !self.blocked.is_empty() {
            ProposalState::PartiallyReady
        } else if self.files.is_empty() {
            ProposalState::Unchanged
        } else {
            ProposalState::Ready
        };
        Ok(())
    }
    fn set_batch(&mut self, batch: &crate::engine::api::DependencyBatchReport) {
        self.independence_unverified = batch
            .independence_unverified
            .iter()
            .map(|key| key.as_str().to_owned())
            .collect();
        self.blocked = batch
            .blocked
            .iter()
            .map(|group| BlockedGroup {
                dependencies: group
                    .requests
                    .iter()
                    .flat_map(|index| {
                        batch.requested[*index]
                            .iter()
                            .map(|key| key.as_str().to_owned())
                    })
                    .collect(),
                diagnostic: group.diagnostic.clone(),
            })
            .collect();
    }
    pub fn finish(&self, session: &dyn Session, output: UpdateOutput) {
        if !output.json
            && let Some(command) = &self.repeat_command
        {
            session.display().status().message(&format!(
                "Repeat this selection ({}): {command}",
                crate::application::shell::NAME
            ));
        }
        if !output.json
            && !self.effective_details(output)
            && !output.no_details
            && (self.observations.is_some()
                || !self.independence_unverified.is_empty()
                || !self.blocked.is_empty())
        {
            session
                .display()
                .status()
                .message("Use --details for more information.");
        }
    }
    pub fn present(&self, session: &dyn Session, output: UpdateOutput) -> Result<()> {
        if output.json {
            session
                .display()
                .status()
                .message(&crate::terminal::json_text(self)?);
            return Ok(());
        }
        if self.requested.is_empty() {
            session
                .display()
                .status()
                .message("No dependencies to update.");
            return Ok(());
        }
        let details = self.effective_details(output);
        session.display().status().message(match self.state {
            ProposalState::Ready => "Update preview",
            ProposalState::Unchanged => "No dependency changes needed.",
            ProposalState::Blocked => "Update preview blocked.",
            ProposalState::Incomplete => "Update preview incomplete.",
            ProposalState::PartiallyReady => "Some independent update groups are blocked.",
        });
        let count = |kind| {
            self.source_kinds
                .values()
                .filter(|value| **value == kind)
                .count()
        };
        let (providers, urls, local) = (count("provider"), count("url"), count("local"));
        if !self.source_kinds.is_empty() {
            let unresolved = self.source_kinds.len() - providers - urls - local;
            session.display().status().message(&format!(
                "{providers} online | {urls} URL (direct) | {local} local{}",
                if unresolved == 0 {
                    String::new()
                } else {
                    format!(" | {unresolved} unresolved")
                }
            ));
        }
        if !self.independence_unverified.is_empty() {
            session
                .display()
                .status()
                .message(&text::independence_unverified(
                    &self.independence_unverified,
                    details,
                ));
        }
        if let Some(observations) = &self.observations {
            cli::show_update_report(
                session,
                observations,
                details,
                output.held || (output.explicit_selection && self.requested.len() == 1),
            );
        }
        let shown = if details {
            self.blocked.len()
        } else {
            self.blocked.len().min(5)
        };
        for group in self.blocked.iter().take(shown) {
            let names = group
                .dependencies
                .iter()
                .map(|key| crate::terminal::display_line(key))
                .collect::<Vec<_>>()
                .join(", ");
            session.display().status().message(&format!(
                "Blocked: {names}\n    {}",
                crate::terminal::display_line(&group.diagnostic.to_string())
            ));
        }
        if shown < self.blocked.len() {
            session.display().status().message(&format!(
                "{} more blocked groups; use --details to show them.",
                self.blocked.len() - shown
            ));
        }
        Ok(())
    }
}
impl Serialize for UpdatePreviewReport {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Discovery<'a> {
            observed_at: &'a str,
            catalog_validation: &'static str,
            release_policy: &'a str,
            scope: &'a AssessmentScope,
            complete: bool,
            summary: AssessmentSummary,
            dependencies: &'a [DependencyAssessment],
            required_dependencies: &'a str,
            required_selections: &'a [ObservedVersion],
            declared_incompatibilities: &'a [DeclaredIncompatibility],
            declarations_complete: bool,
            reasons: &'a [UpdateReason],
            blocking_dependencies: &'a [String],
        }
        #[derive(Serialize)]
        struct Report<'a> {
            schema: u32,
            requested: &'a [String],
            source_kinds: &'a BTreeMap<String, &'static str>,
            discovery: Option<Discovery<'a>>,
            proposal: ProposalState,
            selected: &'a [String],
            changed_selections: &'a [String],
            author_pin_changes: &'a [PinChange],
            file_changes: &'a [Change],
            references: usize,
            blocked_groups: &'a [BlockedGroup],
            independence_unverified: &'a [String],
            diagnostic: &'a Option<Diagnostic>,
        }
        Report {
            schema: 1,
            requested: &self.requested,
            source_kinds: &self.source_kinds,
            discovery: self.observations.as_ref().map(|report| Discovery {
                observed_at: &report.observed_at,
                catalog_validation: UpdateAssessment::CATALOG_VALIDATION_SCOPE,
                release_policy: report.release_policy,
                scope: &report.scope,
                complete: report.is_complete(),
                summary: report.summary(),
                dependencies: &report.dependencies,
                required_dependencies: report.joint.state,
                required_selections: &report.joint.selections,
                declared_incompatibilities: &report.joint.declared_incompatibilities,
                declarations_complete: report.joint.declarations_complete,
                reasons: &report.joint.reasons,
                blocking_dependencies: &report.joint.blocking_roots,
            }),
            proposal: self.state,
            selected: &self.selected,
            changed_selections: &self.changed,
            author_pin_changes: &self.pins,
            file_changes: &self.files,
            references: self.references,
            blocked_groups: &self.blocked,
            independence_unverified: &self.independence_unverified,
            diagnostic: &self.diagnostic,
        }
        .serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::session_mocks::MockCommandSession;

    #[test]
    fn mixed_update_source_coverage_is_visible_without_claiming_catalog_completion() {
        let kinds = BTreeMap::from([
            ("library".into(), "provider"),
            ("direct".into(), "url"),
            ("custom".into(), "local"),
        ]);
        let report = UpdatePreviewReport::new(kinds.keys().cloned().collect(), kinds, None);
        let before = serde_json::to_value(&report).unwrap();
        let (session, messages) = MockCommandSession::new().record_status_messages();
        report.present(&session, UpdateOutput::default()).unwrap();
        let text = messages.lock().unwrap().join("\n");
        assert!(
            text.contains("1 online | 1 URL (direct) | 1 local"),
            "{text}"
        );
        assert!(
            !text.contains("URL and local sources are not included in provider version checks."),
            "{text}"
        );
        assert!(text.contains("incomplete"), "{text}");
        assert!(
            !text.contains("Checked"),
            "No observations were supplied: {text}"
        );
        assert_eq!(before["source_kinds"]["library"], "provider");
        assert_eq!(before["source_kinds"]["direct"], "url");
        assert_eq!(before["source_kinds"]["custom"], "local");
        assert_eq!(serde_json::to_value(&report).unwrap(), before);
        assert_consistent_failure_details();
    }

    fn assert_consistent_failure_details() {
        let mut report = UpdatePreviewReport::new(vec!["root".into()], BTreeMap::new(), None);
        report.failed(&anyhow::anyhow!("Required lookup could not finish"));
        report.independence_unverified = (0..8).map(|i| format!("independent-{i}")).collect();
        report.blocked = (0..8)
            .map(|i| BlockedGroup {
                dependencies: vec![format!("blocked-{i}")],
                diagnostic: report.diagnostic.clone().unwrap(),
            })
            .collect();
        let before = serde_json::to_value(&report).unwrap();
        for (details, no_details, expanded) in [
            (false, false, true),
            (true, false, true),
            (false, true, false),
        ] {
            let (session, messages) = MockCommandSession::new().record_status_messages();
            report
                .present(
                    &session,
                    UpdateOutput {
                        details,
                        no_details,
                        ..Default::default()
                    },
                )
                .unwrap();
            let text = messages.lock().unwrap().join("\n");
            assert_eq!(text.contains("independent-7"), expanded, "{text}");
            assert_eq!(text.contains("blocked-7"), expanded, "{text}");
            assert!(
                text.contains("independent-0") && text.contains("blocked-0"),
                "{text}"
            );
            assert_eq!(serde_json::to_value(&report).unwrap(), before);
        }
    }
}
