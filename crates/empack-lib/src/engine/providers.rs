//! Read-only provider records. Selectors, canonical identities and exact byte assertions
//! remain distinct; this catalog has no project, cache-write or publication capability.
use super::{
    resources::ResourceRequest,
    runtime::{RetainedOutput, WorkScope},
};
use crate::networking::rate_budget::HostBudgetRegistry;
use anyhow::{Context, Result, ensure};
use empack_core::{
    identity::{PinSelector, ProviderProjectId},
    model::{ContentKind, Coverage, ExpectedContent, NonEmpty, ResolvedPin},
};
use std::{sync::Arc, time::Duration};

mod addition;
mod assessment;
pub use assessment::{
    AssessmentCategory, AssessmentProgress, AssessmentRequest, AssessmentScope, AssessmentSummary,
    DeclaredIncompatibility, DependencyAssessment, DependencySelectionError, JointAssessment,
    ObservedVersion, ProviderUpdateAnalysis, UpdateAnalysisOptions, UpdateAssessment, UpdateReason,
    UpdateVersionChoices, UpdateVersionSelector,
};
mod batch;
pub use addition::{
    ProviderAddInput, ProviderAddition, ProviderAdditionOutcome, ProviderArchiveAddition,
    ProviderContent, ProviderContentChoice, ProviderContentInput, ProviderFiles,
    ProviderInputReason,
};
pub use batch::ExactBatch;
mod decisions;
pub use decisions::UnresolvedDependencies;
mod closure;
pub use closure::{
    ClosureIssue, ClosureIssueKind, ClosureLimits, ClosureRequest, ClosureRoot, ClosureSelection,
    ProviderClosure,
};
mod compatible;
pub use compatible::{
    CatalogAssessment, CompatibleRequest, CompatibleSelection, ReleaseChannel, ReleasePolicy,
    SelectionLimits, SelectionObservation,
};
mod identify;
mod modpack;
pub use identify::{Identification, IdentificationLimits, IdentifiedSelection};
pub use modpack::{ModpackArchive, ModpackProject, ModpackSelector};
mod curseforge;
mod modrinth;
mod pages;
mod pin;
mod problem;
pub use pages::DownloadPage;
pub use problem::{CatalogRequest, ProviderRecordProblem, RecordInvariant};
use problem::{identity_error, json, record_error, selection_context};
mod refresh;
mod search;
pub use search::{ProjectCandidate, ProjectSearch, SearchLimits, SearchPage, SearchQuery};
mod selector;
mod transport;
pub use selector::ProjectSelector;
pub use transport::CatalogError;

#[derive(Clone, Copy)]
pub struct CatalogLimits {
    pub response_bytes: u64,
    /// Across every response and retry in one resolution, not per endpoint.
    pub transfer_bytes: u64,
    pub deadline: Duration,
}
impl Default for CatalogLimits {
    fn default() -> Self {
        Self {
            response_bytes: 4 << 20,
            transfer_bytes: 16 << 20,
            deadline: Duration::from_secs(60),
        }
    }
}
/// Provider facts remain separate from the user's desired per-side requirements.
/// In particular, a provider's "optional on server" is not permission to make a
/// required root optional for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentEvidence {
    pub version: Option<String>,
    pub client: Option<String>,
    pub server: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalProject {
    pub id: ProviderProjectId,
    pub slug: String,
    pub title: String,
    /// Project-level advertised kinds; a selected version may support only a subset.
    pub kinds: NonEmpty<ContentKind>,
    pub environment: EnvironmentEvidence,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DependencyRelation {
    Required,
    Optional,
    Incompatible,
    Embedded,
    Tool,
    Include,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderDependency {
    pub project: Option<ProviderProjectId>,
    pub pin: Option<PinSelector>,
    pub filename: Option<String>,
    pub relation: DependencyRelation,
}
impl ProviderDependency {
    pub(crate) fn incompatibility(&self) -> Option<empack_core::model::ProviderIncompatibility> {
        (self.relation == DependencyRelation::Incompatible).then(|| {
            empack_core::model::ProviderIncompatibility {
                project: self.project.clone(),
                selection: self.pin.clone(),
            }
        })
    }
}
/// No Debug implementation: transient locators may include signed query values.
pub struct ProviderFile {
    pub filename: String,
    pub primary: bool,
    pub role: Option<String>,
    pub expected: ExpectedContent,
    pub alternatives: Vec<String>,
}
impl ProviderFile {
    /// Keep only locators permitted in durable documents and exported download references.
    /// Signed execution-only alternatives remain available on the retained provider record.
    pub(in crate::engine) fn persistent_alternatives(&self) -> Vec<String> {
        self.alternatives
            .iter()
            .filter(|url| super::documents::validate_download_url(url).is_ok())
            .cloned()
            .collect()
    }
}
pub struct ProviderResolution {
    pub project: CanonicalProject,
    /// Kinds advertised by this exact selection, distinct from the project-wide union.
    pub kinds: NonEmpty<ContentKind>,
    pub pin: ResolvedPin,
    /// All declared files; selecting a primary file never drops additional records here.
    pub files: NonEmpty<ProviderFile>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub environment: EnvironmentEvidence,
    pub dependencies: Vec<ProviderDependency>,
    /// Catalog completeness is not proof that the transitive closure was resolved.
    pub coverage: Coverage,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ProviderAvailability {
    pub modrinth: bool,
    pub curseforge: bool,
}
impl ProviderAvailability {
    pub fn supports(self, project: &ProviderProjectId) -> bool {
        match project {
            ProviderProjectId::Modrinth(_) => self.modrinth,
            ProviderProjectId::CurseForge(_) => self.curseforge,
        }
    }
}
#[derive(Clone)]
pub struct ProviderCatalog {
    transport: transport::CatalogTransport,
}
impl ProviderCatalog {
    /// Configure fixed provider CDN credentials without exposing them to a caller or locator.
    /// This grants no network authority and performs no requests. Reconfiguration replaces
    /// previous credentials, including clearing a key absent from this catalog.
    pub fn configure_acquisition(
        &self,
        transport: super::acquisition::HttpAcquisition,
    ) -> super::acquisition::HttpAcquisition {
        self.transport.configure_acquisition(transport)
    }

    /// Read-only capability description; it makes no network request or authentication claim.
    pub fn availability(&self) -> ProviderAvailability {
        ProviderAvailability {
            modrinth: true,
            curseforge: self.transport.has_curseforge_key(),
        }
    }
    #[cfg(test)]
    pub(crate) fn for_loopback_tests(origin: &str, key: Option<String>) -> Self {
        Self {
            transport: transport::CatalogTransport::test(origin, key),
        }
    }
    pub fn new(curseforge_key: Option<String>, budgets: Arc<HostBudgetRegistry>) -> Result<Self> {
        Ok(Self {
            transport: transport::CatalogTransport::new(curseforge_key, budgets)?,
        })
    }
    /// A slug/URL is validated against returned metadata, never stored as a canonical ID.
    /// Body buffering and parsing are separately owned, admitted work.
    pub async fn resolve_selector(
        &self,
        scope: &mut WorkScope,
        selector: ProjectSelector,
        limits: CatalogLimits,
    ) -> Result<RetainedOutput<CanonicalProject>> {
        Ok(self
            .resolve_selector_budget(
                scope,
                selector,
                limits,
                transport::RequestBudget::new(limits)?,
            )
            .await?
            .0)
    }
    async fn resolve_selector_budget(
        &self,
        scope: &mut WorkScope,
        selector: ProjectSelector,
        limits: CatalogLimits,
        mut budget: transport::RequestBudget,
    ) -> Result<(RetainedOutput<CanonicalProject>, transport::RequestBudget)> {
        let transport = self.transport.clone();
        let retained = ResourceRequest {
            memory_bytes: limits.response_bytes,
            ..Default::default()
        };
        let work = scope.spawn(
            ResourceRequest {
                jobs: 1,
                open_files: 1,
                ..retained
            },
            retained,
            move |cancel| async move {
                let bytes = transport
                    .project(&selector, &mut budget, &cancel)
                    .await
                    .with_context(|| CatalogRequest::ProjectSelector(selector.clone()))?;
                Ok::<_, anyhow::Error>((selector, bytes, budget))
            },
        )?;
        let bytes = scope.accept(work.wait().await?)?.transpose()?;
        let retained = parse_resources(bytes.1.len() as u64)?;
        let work = scope.spawn_blocking(
            ResourceRequest {
                jobs: 1,
                ..retained
            },
            retained,
            move |cancel| {
                cancel.check()?;
                let ((selector, bytes, budget), _permit) = bytes.into_parts();
                let result = decode_project(&selector, &bytes)?;
                cancel.check()?;
                budget.check_deadline()?;
                Ok::<_, anyhow::Error>((result, budget))
            },
        )?;
        Ok(split_budget(scope.accept(work.wait().await?)?.transpose()?))
    }
    /// Resolve only the requested project-owned pin. Compatibility selection is a separate
    /// planning decision; an exact request cannot quietly pick a different file/version.
    pub async fn resolve_exact(
        &self,
        scope: &mut WorkScope,
        pin: ResolvedPin,
        limits: CatalogLimits,
    ) -> Result<RetainedOutput<ProviderResolution>> {
        Ok(self
            .resolve_exact_budget(scope, pin, limits, transport::RequestBudget::new(limits)?)
            .await?
            .0)
    }
    async fn resolve_exact_budget(
        &self,
        scope: &mut WorkScope,
        pin: ResolvedPin,
        limits: CatalogLimits,
        mut budget: transport::RequestBudget,
    ) -> Result<(RetainedOutput<ProviderResolution>, transport::RequestBudget)> {
        pin.validate()?;
        let transport = self.transport.clone();
        let retained = ResourceRequest {
            memory_bytes: limits
                .response_bytes
                .checked_mul(2)
                .ok_or(CatalogError::Limit)?,
            ..Default::default()
        };
        let work = scope.spawn(
            ResourceRequest {
                jobs: 1,
                open_files: 1,
                ..retained
            },
            retained,
            move |cancel| async move {
                let selector = ProjectSelector::canonical(pin.project.clone());
                let project = transport
                    .project(&selector, &mut budget, &cancel)
                    .await
                    .with_context(|| CatalogRequest::Project(pin.clone()))?;
                let file = transport
                    .selection(&pin, &mut budget, &cancel)
                    .await
                    .with_context(|| CatalogRequest::Selection(pin.clone()))?;
                Ok::<_, anyhow::Error>((selector, pin, project, file, budget))
            },
        )?;
        let bytes = scope.accept(work.wait().await?)?.transpose()?;
        let retained = parse_resources(
            (bytes.2.len() as u64)
                .checked_add(bytes.3.len() as u64)
                .ok_or(CatalogError::Limit)?,
        )?;
        let work = scope.spawn_blocking(
            ResourceRequest {
                jobs: 1,
                ..retained
            },
            retained,
            move |cancel| {
                cancel.check()?;
                let ((selector, pin, project, file, budget), _permit) = bytes.into_parts();
                let project = decode_project(&selector, &project)?;
                let result = match &pin.project {
                    ProviderProjectId::Modrinth(_) => modrinth::selection(project, &pin, &file),
                    ProviderProjectId::CurseForge(_) => curseforge::selection(project, &pin, &file),
                }?;
                cancel.check()?;
                budget.check_deadline()?;
                Ok::<_, anyhow::Error>((result, budget))
            },
        )?;
        Ok(split_budget(scope.accept(work.wait().await?)?.transpose()?))
    }
}
fn split_budget<T>(
    value: RetainedOutput<(T, transport::RequestBudget)>,
) -> (RetainedOutput<T>, transport::RequestBudget) {
    let mut budget = None;
    let value = value.map(|(value, next)| {
        budget = Some(next);
        value
    });
    (value, budget.expect("catalog operation returns its budget"))
}
fn parse_resources(response_bytes: u64) -> Result<ResourceRequest> {
    // Admission estimate for DTO and normalized strings; response bytes are independently bounded.
    Ok(ResourceRequest {
        memory_bytes: response_bytes
            .checked_mul(16)
            .and_then(|bytes| bytes.checked_add(4096))
            .ok_or(CatalogError::Limit)?,
        ..Default::default()
    })
}
fn decode_project(selector: &ProjectSelector, bytes: &[u8]) -> Result<CanonicalProject> {
    let project = match selector.provider() {
        empack_core::model::ProviderKind::Modrinth => modrinth::project(bytes),
        empack_core::model::ProviderKind::CurseForge => {
            curseforge::project(bytes, selector.is_slug())
        }
    }?;
    ensure!(selector.matches(&project), CatalogError::Identity);
    Ok(project)
}
fn filename(value: &str) -> Result<()> {
    let path = empack_core::path::PortableRelPath::parse(
        value,
        empack_core::path::PathSyntax::ProjectContent,
    )
    .map_err(|_| CatalogError::InvalidRecord)?;
    ensure!(!path.as_str().contains('/'), CatalogError::InvalidRecord);
    Ok(())
}
fn download_locator(value: &str) -> Result<()> {
    let url = reqwest::Url::parse(value).map_err(|_| CatalogError::InvalidRecord)?;
    let allowed = url.scheme() == "https";
    #[cfg(test)]
    let allowed = allowed
        || (url.scheme() == "http"
            && url.host_str().is_some_and(|host| {
                host.parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
            }));
    ensure!(
        allowed
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none(),
        CatalogError::InvalidRecord
    );
    // Execution-only locators may be signed. Durable document encoding separately rejects them.
    Ok(())
}
#[cfg(test)]
mod tests;
