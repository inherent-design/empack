//! Stable public classifications; human-readable error chains remain supplemental.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum DiagnosticCode {
    AuthorizationDenied,
    /// Signature/envelope authentication failed against enrolled publisher keys.
    PublisherAuthenticationFailed,
    /// Exact release payload bytes differ from the selected content address.
    ReleaseIdentityMismatch,
    /// The selected executable cannot satisfy the release's engine requirement.
    IncompatibleEngine,
    StaleSnapshot,
    /// Author/bindings semantics changed; reconcile intent rather than native recovery.
    AuthoringChanged,
    /// An explicit update group must include retained dependency context.
    DependencyResolutionRequired,
    /// A retained selection has a known required edge to selected content.
    DependencyRequired,
    /// Missing retained edge evidence prevents deletion without an explicit acknowledgement.
    DependencyEvidenceIncomplete,
    DigestMismatch,
    SizeMismatch,
    InvalidDigest,
    UnsupportedConversion,
    PublicationConflict,
    RecoveryRequired,
    ExecutionUncertain,
    RuntimeRecoveryRequired,
    Interrupted,
    ResourceAdmission,
    AcquisitionFailed,
    OperationFailed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagnosticPhase {
    Preparation,
    Authorization,
    Acquisition,
    Verification,
    Publication,
    Execution,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecoveryClassification {
    /// The diagnostic alone makes no claim about publication state.
    Unclassified,
    NotPublished,
    PartiallyCompleted,
    InspectRecovery,
    Required,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeFailurePhase {
    Driver,
    Retirement,
}
/// Safe typed runtime classifications, without arbitrary panic or transport text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeFailure {
    pub phase: RuntimeFailurePhase,
    pub code: String,
}
/// Values are optional when the failing boundary cannot establish them. This envelope
/// never copies an arbitrary error message or download locator into serializable evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequiredDependencyLookup {
    pub required: String,
    pub from: String,
    pub game_versions: Vec<String>,
    pub loader: String,
    pub releases: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: DiagnosticCode,
    pub phase: DiagnosticPhase,
    pub object: Option<String>,
    pub expected: Option<String>,
    pub observed: Option<String>,
    /// Structured request facts for human presentation; legacy diagnostic fields remain intact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_dependency: Option<RequiredDependencyLookup>,
    /// Exact logical keys from the typed refusal, never provider titles or locators.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_selections: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_failures: Vec<RuntimeFailure>,
    pub recovery: RecoveryClassification,
}
// Display is supplemental human context. Codes and serialized fields remain
// stable, and no caller classifies a failure by this wording.
impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use DiagnosticCode::*;
        let summary = match self.code {
            AuthorizationDenied => "Permission was denied",
            PublisherAuthenticationFailed => "The publisher signature could not be verified",
            ReleaseIdentityMismatch => "The release does not match the selected content",
            IncompatibleEngine => "This release needs a different empack version",
            StaleSnapshot => "Inputs changed after this operation was prepared",
            AuthoringChanged => "Author files changed since the lock was created",
            DependencyResolutionRequired => "Related dependencies need to be resolved together",
            DependencyRequired => {
                "Retained dependencies require selected content; keep the content or explicitly select its dependents"
            }
            DependencyEvidenceIncomplete => {
                "Retained dependency evidence is incomplete; resolve it, accept the unknown dependency risk with --acknowledge-unknown, or use --forget while keeping installed content. Known required dependencies still block content removal"
            }
            DigestMismatch => "A file checksum does not match",
            SizeMismatch => "A file size does not match",
            InvalidDigest => "A checksum is invalid",
            UnsupportedConversion => "The requested conversion is not supported",
            PublicationConflict => "The planned changes conflict with the current files",
            RecoveryRequired => "An interrupted file change needs recovery",
            ExecutionUncertain => "The operation's final state could not be confirmed",
            RuntimeRecoveryRequired => "Runtime ownership needs recovery",
            Interrupted => "Operation interrupted",
            ResourceAdmission => "The operation could not obtain its required resources",
            AcquisitionFailed => "A required download or file could not be acquired",
            OperationFailed => "Operation failed",
        };
        let phase = match self.phase {
            DiagnosticPhase::Preparation => "preparing the operation",
            DiagnosticPhase::Authorization => "checking permission",
            DiagnosticPhase::Acquisition => "downloading or reading files",
            DiagnosticPhase::Verification => "checking files",
            DiagnosticPhase::Publication => "saving changes",
            DiagnosticPhase::Execution => "running the operation",
        };
        write!(f, "{summary} (while {phase})")?;
        for (label, value) in [
            ("Item", &self.object),
            ("Expected", &self.expected),
            ("Observed", &self.observed),
        ] {
            if let Some(value) = value {
                write!(f, "; {label}: {}", crate::terminal::display_line(value))?;
            }
        }
        if !self.related_selections.is_empty() {
            write!(f, "; Affected retained selections: ")?;
            for (index, key) in self.related_selections.iter().enumerate() {
                if index != 0 {
                    write!(f, ", ")?;
                }
                write!(f, "{}", crate::terminal::display_line(key))?;
            }
        }
        for failure in &self.runtime_failures {
            write!(
                f,
                "; {} failure: {}",
                match failure.phase {
                    RuntimeFailurePhase::Driver => "Driver",
                    RuntimeFailurePhase::Retirement => "Worker retirement",
                },
                crate::terminal::display_line(&failure.code)
            )?;
        }
        match self.recovery {
            RecoveryClassification::Required => {
                write!(f, ". Recovery is required before retrying.")
            }
            RecoveryClassification::InspectRecovery => write!(
                f,
                ". Inspect recovery before retrying; completion is not confirmed."
            ),
            RecoveryClassification::PartiallyCompleted => write!(
                f,
                ". Some work completed; inspect the result before retrying."
            ),
            RecoveryClassification::Unclassified | RecoveryClassification::NotPublished => Ok(()),
        }
    }
}
impl std::error::Error for Diagnostic {}

impl Diagnostic {
    pub fn new(code: DiagnosticCode, phase: DiagnosticPhase) -> Self {
        Self {
            code,
            phase,
            object: None,
            expected: None,
            observed: None,
            required_dependency: None,
            related_selections: Vec::new(),
            runtime_failures: Vec::new(),
            recovery: RecoveryClassification::Unclassified,
        }
    }
    pub(crate) fn retain_runtime_failures<T>(
        &mut self,
        details: &super::runtime::TerminalDetails<T>,
    ) {
        use super::runtime::{OperationOutcome, RuntimeError};
        let code = |error: &RuntimeError| match error {
            RuntimeError::Admission(_) => "resource-admission",
            RuntimeError::NoRuntime => "no-runtime",
            RuntimeError::RegistryFull => "registry-full",
            RuntimeError::Closed => "closed",
            RuntimeError::Cancelled => "cancelled",
            RuntimeError::StaleResult => "stale-result",
            RuntimeError::Panicked => "panicked",
            RuntimeError::InvalidReservation => "invalid-reservation",
            RuntimeError::IdentifierExhausted => "identifier-exhausted",
        };
        self.runtime_failures.clear();
        if let OperationOutcome::Failed(error) = &**details.driver() {
            self.runtime_failures.push(RuntimeFailure {
                phase: RuntimeFailurePhase::Driver,
                code: code(error).into(),
            });
        }
        self.runtime_failures
            .extend(
                details
                    .retirement_failures()
                    .iter()
                    .map(|error| RuntimeFailure {
                        phase: RuntimeFailurePhase::Retirement,
                        code: code(error).into(),
                    }),
            );
    }
    /// Inspect typed causes only; message wording is never a classification input.
    pub fn from_error(error: &anyhow::Error, phase: DiagnosticPhase) -> Self {
        use DiagnosticCode::*;
        if let Some(value) = error.downcast_ref::<Self>() {
            return value.clone();
        }
        if error.is::<super::documents::AuthoringChanged>() {
            return Self::new(AuthoringChanged, phase);
        }
        if error.is::<super::providers::UnresolvedDependencies>() {
            return Self::new(DependencyResolutionRequired, phase);
        }
        if let Some(refusal) = error.downcast_ref::<empack_core::removal::RemovalError>() {
            use empack_core::removal::RemovalError;
            let (code, keys) = match refusal {
                RemovalError::RequiredBy(keys) => (DependencyRequired, keys),
                RemovalError::IncompleteEvidence(keys) => (DependencyEvidenceIncomplete, keys),
                _ => return Self::new(OperationFailed, phase),
            };
            let mut diagnostic = Self::new(code, phase);
            diagnostic.related_selections =
                keys.iter().map(|key| key.as_str().to_owned()).collect();
            return diagnostic;
        }
        if matches!(
            error.downcast_ref::<empack_core::addition::AdditionError>(),
            Some(
                empack_core::addition::AdditionError::RequiredBy(_)
                    | empack_core::addition::AdditionError::RetainedSelectionConflict(_)
            )
        ) {
            return Self::new(DependencyResolutionRequired, phase);
        }
        if error.is::<super::api::RuntimeRecoveryRequired>() {
            let mut diagnostic = Self::new(RuntimeRecoveryRequired, DiagnosticPhase::Execution);
            diagnostic.recovery = RecoveryClassification::Required;
            return diagnostic;
        }
        // Runtime admission keeps its typed cause even through the transparent runtime wrapper.
        let admission = error
            .downcast_ref::<super::resources::AdmissionError>()
            .or_else(
                || match error.downcast_ref::<super::runtime::RuntimeError>() {
                    Some(super::runtime::RuntimeError::Admission(cause)) => Some(cause),
                    _ => None,
                },
            );
        if let Some(admission) = admission {
            use super::resources::AdmissionError;
            let mut diagnostic = Self::new(ResourceAdmission, phase);
            let values = match *admission {
                AdmissionError::TooLarge {
                    resource,
                    requested,
                    maximum,
                } => Some((resource, requested, maximum)),
                AdmissionError::Busy {
                    resource,
                    requested,
                    available,
                } => Some((resource, requested, available)),
                _ => None,
            };
            if let Some((resource, requested, capacity)) = values {
                diagnostic.object = Some(resource.to_string());
                diagnostic.expected = Some(resource.quantity(capacity));
                diagnostic.observed = Some(resource.quantity(requested));
            }
            return diagnostic;
        }
        if !error.is::<crate::application::process_runtime::Interrupted>()
            && let (Some(request), Some(cause)) = (
                error.downcast_ref::<super::providers::CatalogRequest>(),
                error.downcast_ref::<super::providers::CatalogError>(),
            )
        {
            let mut diagnostic = Self::new(AcquisitionFailed, DiagnosticPhase::Acquisition);
            diagnostic.object = Some(request.identity());
            diagnostic.expected = Some(request.record().to_owned());
            diagnostic.observed = Some(cause.code().to_owned());
            return diagnostic;
        }
        let code = if error.is::<crate::application::process_runtime::Interrupted>() {
            Interrupted
        } else if let Some(digest) = error.downcast_ref::<empack_core::digest::DigestError>() {
            if matches!(digest, empack_core::digest::DigestError::Mismatch(_)) {
                DigestMismatch
            } else {
                InvalidDigest
            }
        } else if error.is::<super::acquisition::TransferError>() {
            AcquisitionFailed
        } else if error.is::<super::publication::RecoveryRequired>() {
            RecoveryRequired
        } else {
            OperationFailed
        };
        let phase = if error.is::<super::acquisition::TransferError>() {
            DiagnosticPhase::Acquisition
        } else if error.is::<empack_core::digest::DigestError>() {
            DiagnosticPhase::Verification
        } else if error.is::<super::publication::RecoveryRequired>() {
            DiagnosticPhase::Publication
        } else {
            phase
        };
        Self::new(code, phase)
    }
}
impl super::api::ExecutionOutcome {
    /// Machine-readable classification with publication state taken from the owned outcome.
    pub fn diagnostic(&self) -> Option<Diagnostic> {
        use super::api::ExecutionOutcome::*;
        let (mut diagnostic, recovery) = match self {
            Completed(_) | NeedsInput(_) => return None,
            PartiallyCompleted { cause, .. } => (
                Diagnostic::from_error(cause, DiagnosticPhase::Execution),
                RecoveryClassification::PartiallyCompleted,
            ),
            FailedBeforePublication(cause) => (
                Diagnostic::from_error(cause, DiagnosticPhase::Execution),
                RecoveryClassification::NotPublished,
            ),
            InterruptedBeforePublication => (
                Diagnostic::new(DiagnosticCode::Interrupted, DiagnosticPhase::Execution),
                RecoveryClassification::NotPublished,
            ),
            ExecutionUncertain(cause) if cause.is::<super::api::RuntimeRecoveryRequired>() => (
                Diagnostic::from_error(cause, DiagnosticPhase::Execution),
                RecoveryClassification::Required,
            ),
            ExecutionUncertain(_) => (
                Diagnostic::new(
                    DiagnosticCode::ExecutionUncertain,
                    DiagnosticPhase::Publication,
                ),
                RecoveryClassification::InspectRecovery,
            ),
            RecoveryRequired { operation, cause } => {
                let mut diagnostic = Diagnostic::from_error(cause, DiagnosticPhase::Publication);
                if diagnostic.code == DiagnosticCode::OperationFailed {
                    diagnostic.code = DiagnosticCode::RecoveryRequired;
                }
                if diagnostic.object.is_none() {
                    diagnostic.object = Some(operation.clone());
                }
                (diagnostic, RecoveryClassification::Required)
            }
        };
        diagnostic.recovery = recovery;
        Some(diagnostic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::api::ExecutionOutcome;
    #[test]
    fn removal_refusals_preserve_typed_keys_and_uncertainty_in_text_and_json() {
        use empack_core::{model::DependencyKey, removal::RemovalError};
        let keys = vec![
            DependencyKey::parse("local").unwrap(),
            DependencyKey::parse("renderer").unwrap(),
        ];
        for (error, code, acknowledgement) in [
            (
                RemovalError::RequiredBy(keys.clone()),
                DiagnosticCode::DependencyRequired,
                false,
            ),
            (
                RemovalError::IncompleteEvidence(keys),
                DiagnosticCode::DependencyEvidenceIncomplete,
                true,
            ),
        ] {
            let error = anyhow::Error::new(error).context("prepare selected removal");
            let diagnostic = ExecutionOutcome::FailedBeforePublication(error)
                .diagnostic()
                .unwrap();
            assert_eq!(diagnostic.code, code);
            assert_eq!(diagnostic.recovery, RecoveryClassification::NotPublished);
            assert_eq!(diagnostic.related_selections, ["local", "renderer"]);
            let value = serde_json::to_value(&diagnostic).unwrap();
            assert_eq!(
                value["related_selections"],
                serde_json::json!(["local", "renderer"])
            );
            assert_eq!(
                serde_json::from_value::<Diagnostic>(value).unwrap(),
                diagnostic
            );
            let text = diagnostic.to_string();
            assert!(
                text.contains("Affected retained selections: local, renderer"),
                "{text}"
            );
            assert_eq!(text.contains("--acknowledge-unknown"), acknowledgement);
            assert_eq!(text.contains("--forget"), acknowledgement);
        }
        let misleading = anyhow::anyhow!("Retained dependency evidence is incomplete: renderer");
        let diagnostic = Diagnostic::from_error(&misleading, DiagnosticPhase::Preparation);
        assert_eq!(diagnostic.code, DiagnosticCode::OperationFailed);
        assert!(diagnostic.related_selections.is_empty());
        let value = serde_json::to_value(&diagnostic).unwrap();
        assert!(value.get("related_selections").is_none());
        assert!(value.get("runtime_failures").is_none());
        assert_eq!(
            serde_json::from_value::<Diagnostic>(value).unwrap(),
            diagnostic
        );
        // Diagnostic DTOs can also be supplied by another caller. Their string
        // fields do not inherit the native producer's fixed-code vocabulary.
        let mut supplied = diagnostic;
        supplied.runtime_failures.push(RuntimeFailure {
            phase: RuntimeFailurePhase::Retirement,
            code: "untrusted\n\u{1b}[31m".into(),
        });
        let text = supplied.to_string();
        assert!(!text.contains('\n') && !text.contains('\u{1b}'), "{text:?}");
    }

    #[test]
    fn runtime_retirement_has_a_distinct_machine_readable_recovery_route() {
        let cause = anyhow::Error::new(crate::application::process_runtime::Interrupted)
            .context(crate::engine::api::RuntimeRecoveryRequired);
        let diagnostic = ExecutionOutcome::ExecutionUncertain(cause)
            .diagnostic()
            .unwrap();
        assert_eq!(diagnostic.code, DiagnosticCode::RuntimeRecoveryRequired);
        assert_eq!(diagnostic.phase, DiagnosticPhase::Execution);
        assert_eq!(diagnostic.recovery, RecoveryClassification::Required);
    }
    #[test]
    fn admission_diagnostics_survive_runtime_and_context_wrappers() {
        use crate::engine::{
            resources::{AdmissionError, ResourceKind},
            runtime::RuntimeError,
        };
        for wrapped in [false, true] {
            for busy in [false, true] {
                let error = if busy {
                    AdmissionError::Busy {
                        resource: ResourceKind::MemoryBytes,
                        requested: 1152 << 20,
                        available: 512 << 20,
                    }
                } else {
                    AdmissionError::TooLarge {
                        resource: ResourceKind::MemoryBytes,
                        requested: 1152 << 20,
                        maximum: 512 << 20,
                    }
                };
                let cause = if wrapped {
                    anyhow::Error::new(RuntimeError::Admission(error))
                } else {
                    anyhow::Error::new(error)
                }
                .context("Cannot start installer");
                let outcome = ExecutionOutcome::FailedBeforePublication(cause);
                let diagnostic = outcome.diagnostic().unwrap();
                assert_eq!(diagnostic.code, DiagnosticCode::ResourceAdmission);
                assert_eq!(diagnostic.phase, DiagnosticPhase::Execution);
                assert_eq!(diagnostic.recovery, RecoveryClassification::NotPublished);
                assert_eq!(diagnostic.object.as_deref(), Some("estimated memory"));
                assert_eq!(
                    diagnostic.expected.as_deref(),
                    Some("512.0 MiB (536870912 bytes)")
                );
                assert_eq!(
                    diagnostic.observed.as_deref(),
                    Some("1152.0 MiB (1207959552 bytes)")
                );
            }
        }
    }

    #[test]
    fn classification_uses_causes_and_owned_outcome_not_message_text() {
        let error = anyhow::Error::new(empack_core::digest::DigestError::Mismatch(
            empack_core::digest::DigestAlgorithm::Sha256,
        ))
        .context("arbitrary wording");
        let diagnostic = ExecutionOutcome::FailedBeforePublication(error)
            .diagnostic()
            .unwrap();
        assert_eq!(diagnostic.code, DiagnosticCode::DigestMismatch);
        assert_eq!(diagnostic.recovery, RecoveryClassification::NotPublished);
        let misleading = anyhow::anyhow!("digest mismatch; https://host/?secret=hidden");
        let diagnostic = Diagnostic::from_error(&misleading, DiagnosticPhase::Execution);
        assert_eq!(diagnostic.code, DiagnosticCode::OperationFailed);
        assert!(
            !serde_json::to_string(&diagnostic)
                .unwrap()
                .contains("hidden")
        );
    }
    #[test]
    fn typed_transfer_phase_survives_execution_wrapping() {
        let cause = anyhow::Error::new(crate::engine::acquisition::TransferError::Server(503))
            .context("catalog acquisition");
        let diagnostic = ExecutionOutcome::FailedBeforePublication(cause)
            .diagnostic()
            .unwrap();
        assert_eq!(diagnostic.code, DiagnosticCode::AcquisitionFailed);
        assert_eq!(diagnostic.phase, DiagnosticPhase::Acquisition);
        assert_eq!(diagnostic.recovery, RecoveryClassification::NotPublished);
    }
    #[test]
    fn recovery_state_survives_a_specific_failure_code() {
        let cause = Diagnostic::new(
            DiagnosticCode::PublicationConflict,
            DiagnosticPhase::Publication,
        );
        let outcome = ExecutionOutcome::RecoveryRequired {
            operation: "op-example".into(),
            cause: cause.into(),
        };
        let diagnostic = outcome.diagnostic().unwrap();
        assert_eq!(diagnostic.code, DiagnosticCode::PublicationConflict);
        assert_eq!(diagnostic.recovery, RecoveryClassification::Required);
        assert_eq!(diagnostic.object.as_deref(), Some("op-example"));
        assert!(
            serde_json::to_string(&diagnostic)
                .unwrap()
                .contains("publication-conflict")
        );
    }
}
