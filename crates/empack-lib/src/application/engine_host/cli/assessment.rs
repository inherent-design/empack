//! Human provider findings; command execution and proposal readiness have one update owner.
use crate::engine::providers::UpdateAssessment;

pub(super) fn show_update_report(
    session: &dyn crate::application::session::Session,
    report: &UpdateAssessment,
    details: bool,
    held: bool,
) {
    text::show_findings(session, report, details, held)
}
mod text;
