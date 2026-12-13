//! Bounded compatible selection is a resolver operation, never an implicit build/update effect.
use super::*;
use crate::application::process_runtime::Cancellation;
use anyhow::Context;
use empack_core::model::{GameVersion, LoaderKind, ProviderKind};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseChannel {
    Release,
    Beta,
    Alpha,
}
pub use empack_core::model::ReleasePolicy;
#[derive(Debug, Clone)]
pub struct CompatibleRequest {
    pub project: ProviderProjectId,
    pub kind: ContentKind,
    /// Primary version first, then explicitly accepted alternatives. These are not SemVer ranges.
    pub game_versions: NonEmpty<GameVersion>,
    pub loader: LoaderKind,
    pub releases: ReleasePolicy,
}
#[derive(Clone, Copy)]
pub struct SelectionLimits {
    pub catalog: CatalogLimits,
    /// Across pages and alternate game-version queries, including duplicate records.
    pub candidates: usize,
    pub pages: usize,
}
impl Default for SelectionLimits {
    fn default() -> Self {
        Self {
            catalog: CatalogLimits::default(),
            candidates: 10_000,
            pages: 128,
        }
    }
}
pub struct CompatibleSelection {
    /// The requested kind satisfied by the selected version.
    pub kind: ContentKind,
    pub resolution: ProviderResolution,
    pub channel: ReleaseChannel,
    pub published_at: String,
    pub matched_game: GameVersion,
}
impl ProviderResolution {
    /// Check an exact selection's kind, game and loader against an authored environment.
    /// Explicit pins need not follow the release-channel preference used for new selection.
    pub fn verify_compatibility(
        &self,
        kind: ContentKind,
        games: &NonEmpty<GameVersion>,
        loader: LoaderKind,
    ) -> Result<()> {
        ensure!(
            self.kinds.as_slice().contains(&kind),
            CatalogError::ContentKindMismatch
        );
        ensure!(
            games.as_slice().iter().any(|game| self
                .game_versions
                .iter()
                .any(|value| value == game.as_str()))
                && loader_matches(
                    &self.loaders,
                    &CompatibleRequest {
                        project: self.pin.project.clone(),
                        kind,
                        game_versions: games.clone(),
                        loader,
                        releases: ReleasePolicy::PreferStable
                    }
                ),
            CatalogError::NoCompatibleSelection
        );
        Ok(())
    }
}

/// A catalog observation, not a file acquisition or an executable update plan.
#[derive(Debug, Clone)]
pub struct SelectionObservation {
    pub pin: ResolvedPin,
    pub version: Option<String>,
    pub published_at: String,
    pub channel: ReleaseChannel,
}
/// Complete bounded scan of the provider's available version catalog.
/// Retained pages keep their resource reservations until the assessment is dropped.
pub struct CatalogAssessment {
    pub permitted: Option<SelectionObservation>,
    pub compatible: Option<SelectionObservation>,
    pub upstream: Option<SelectionObservation>,
    pub observed_records: usize,
    _pages: Vec<RetainedOutput<Page>>,
}
#[derive(Clone, Copy)]
pub(super) enum CatalogScanMode {
    Resolve,
    Observe,
    Choose,
}
/// Which existing catalog facts this scan must retain, without changing admission.
#[derive(Clone, Copy)]
pub(super) struct CatalogScanOptions<'a> {
    pub mode: CatalogScanMode,
    pub tracked: &'a [ResolvedPin],
}
impl CatalogScanOptions<'_> {
    pub(super) fn new(mode: CatalogScanMode) -> Self {
        Self { mode, tracked: &[] }
    }
}
impl CatalogAssessment {
    /// Metadata for an explicitly tracked identity, independently of candidate ranking.
    /// Missing evidence remains absent and never admits an otherwise ineligible file.
    pub(super) fn observation(&self, pin: &ResolvedPin) -> Option<&SelectionObservation> {
        self._pages
            .iter()
            .flat_map(|page| &page.observations)
            .find(|value| &value.pin == pin)
    }

    pub(super) fn project(&self) -> Option<&CanonicalProject> {
        self._pages
            .iter()
            .flat_map(|page| &page.candidates)
            .next()
            .map(|candidate| &candidate.selected.resolution.project)
    }

    /// Runtime-eligible observations from a complete bounded choice scan. An exact
    /// deliberate pin may override release preference, but never runtime admission.
    pub(super) fn choices(&self) -> Vec<SelectionObservation> {
        let mut choices: Vec<_> = self._pages.iter().flat_map(|page| &page.choices).collect();
        choices.sort_by(|a, b| a.0.cmp(&b.0));
        choices
            .into_iter()
            .map(|(_, observation)| observation.clone())
            .collect()
    }
}
struct CatalogScan {
    pages: Vec<RetainedOutput<Page>>,
    best: Option<(usize, usize)>,
    count: usize,
    budget: transport::RequestBudget,
}
type SelectionRank = (u8, usize, std::cmp::Reverse<OffsetDateTime>, ResolvedPin);
type ObservationRank = (usize, std::cmp::Reverse<OffsetDateTime>, ResolvedPin);
struct Candidate {
    selected: CompatibleSelection,
    rank: SelectionRank,
}
struct Page {
    /// At most the current and explicitly selected identities, not the whole catalog.
    observations: Vec<SelectionObservation>,
    choices: Vec<(SelectionRank, SelectionObservation)>,
    candidates: Vec<Candidate>,
    policy_observation: Option<SelectionObservation>,
    compatible: Option<(ObservationRank, SelectionObservation)>,
    upstream: Option<(ObservationRank, SelectionObservation)>,
    /// All record identities, including filtered records, to detect conflicting observations.
    seen: Vec<(ResolvedPin, [u8; 32])>,
    count: usize,
    next: Option<usize>,
    total: Option<usize>,
}
enum Request {
    Project(ProviderProjectId),
    Versions {
        project: ProviderProjectId,
        games: Vec<String>,
        index: usize,
    },
}
impl ProviderCatalog {
    /// Resolve a fresh exact selection. Sync callers retain a valid existing lock; only missing
    /// resolution or an explicit update should call this. Every page shares one byte/deadline budget.
    pub async fn resolve_compatible(
        &self,
        scope: &mut WorkScope,
        request: CompatibleRequest,
        limits: SelectionLimits,
    ) -> Result<RetainedOutput<CompatibleSelection>> {
        Ok(self
            .resolve_compatible_budget(
                scope,
                request,
                limits,
                transport::RequestBudget::new(limits.catalog)?,
            )
            .await?
            .0)
    }
    pub(super) async fn resolve_compatible_budget(
        &self,
        scope: &mut WorkScope,
        request: CompatibleRequest,
        limits: SelectionLimits,
        budget: transport::RequestBudget,
    ) -> Result<(
        RetainedOutput<CompatibleSelection>,
        transport::RequestBudget,
    )> {
        let mut scan = self
            .scan_catalog(
                scope,
                request,
                limits,
                budget,
                CatalogScanOptions::new(CatalogScanMode::Resolve),
                None,
            )
            .await?;
        let (page, candidate) = scan.best.ok_or(CatalogError::NoCompatibleSelection)?;
        Ok((
            scan.pages
                .swap_remove(page)
                .map(|mut page| page.candidates.swap_remove(candidate).selected),
            scan.budget,
        ))
    }
    /// Observe policy-permitted, compatible and upstream selections without changing a project.
    /// A failed or truncated scan returns an error rather than a partial latest-version claim.
    pub async fn assess_versions(
        &self,
        scope: &mut WorkScope,
        request: CompatibleRequest,
        limits: SelectionLimits,
    ) -> Result<CatalogAssessment> {
        self.assess_versions_budget(
            scope,
            request,
            limits,
            transport::RequestBudget::new(limits.catalog)?,
            None,
            CatalogScanOptions::new(CatalogScanMode::Observe),
        )
        .await
        .map(|value| value.0)
    }
    pub(super) async fn assess_versions_budget(
        &self,
        scope: &mut WorkScope,
        request: CompatibleRequest,
        limits: SelectionLimits,
        budget: transport::RequestBudget,
        progress: Option<&(dyn Fn(usize) + Sync)>,
        options: CatalogScanOptions<'_>,
    ) -> Result<(CatalogAssessment, transport::RequestBudget)> {
        ensure!(options.tracked.len() <= 2, CatalogError::Limit);
        let scan = self
            .scan_catalog(scope, request, limits, budget, options, progress)
            .await?;
        let permitted = scan
            .best
            .and_then(|(page, _)| scan.pages[page].policy_observation.clone());
        let compatible = scan
            .pages
            .iter()
            .filter_map(|page| page.compatible.as_ref())
            .min_by(|a, b| a.0.cmp(&b.0))
            .map(|(_, value)| value.clone());
        let upstream = scan
            .pages
            .iter()
            .filter_map(|page| page.upstream.as_ref())
            .min_by(|a, b| a.0.cmp(&b.0))
            .map(|(_, value)| value.clone());
        Ok((
            CatalogAssessment {
                permitted,
                compatible,
                upstream,
                observed_records: scan.count,
                _pages: scan.pages,
            },
            scan.budget,
        ))
    }
    async fn scan_catalog(
        &self,
        scope: &mut WorkScope,
        request: CompatibleRequest,
        limits: SelectionLimits,
        budget: transport::RequestBudget,
        options: CatalogScanOptions<'_>,
        progress: Option<&(dyn Fn(usize) + Sync)>,
    ) -> Result<CatalogScan> {
        let mode = options.mode;
        ensure!(
            limits.candidates > 0 && limits.pages > 0,
            CatalogError::Limit
        );
        let raw = fetch(
            self.transport.clone(),
            scope,
            Request::Project(request.project.clone()),
            budget,
            limits.catalog,
        )
        .await?;
        let project_bytes = raw.0.len() as u64;
        let retained = parse_resources(project_bytes)?;
        let selector = ProjectSelector::canonical(request.project.clone());
        let work = scope.spawn_blocking(
            ResourceRequest {
                jobs: 1,
                ..retained
            },
            retained,
            move |cancel| {
                cancel.check()?;
                let ((bytes, budget), _permit) = raw.into_parts();
                Ok::<_, anyhow::Error>((decode_project(&selector, &bytes)?, budget))
            },
        )?;
        let parsed = scope.accept(work.wait().await?)?.transpose()?;
        let ((project, mut budget), _project_permit) = parsed.into_parts();
        ensure!(
            project.kinds.as_slice().contains(&request.kind),
            CatalogError::ContentKindMismatch
        );
        let mut unique_games = BTreeSet::new();
        let normalized_project_bytes = project_storage(&project)?;
        let games: Vec<String> = request
            .game_versions
            .as_slice()
            .iter()
            .map(|value| value.as_str().to_owned())
            .filter(|value| unique_games.insert(value.clone()))
            .collect();
        // CurseForge accepts one gameVersion filter. Modrinth accepts the whole explicit list.
        let queries = if !matches!(mode, CatalogScanMode::Resolve) {
            vec![Vec::new()]
        } else {
            match &request.project {
                ProviderProjectId::Modrinth(_) => vec![games],
                ProviderProjectId::CurseForge(_) => {
                    games.into_iter().map(|game| vec![game]).collect()
                }
            }
        };
        let mut pages: Vec<RetainedOutput<Page>> = Vec::new();
        let mut seen = BTreeMap::new();
        let mut count = 0usize;
        let mut best: Option<(usize, usize)> = None;
        for games in queries {
            let mut index = 0;
            let mut total = None;
            let mut query_seen = BTreeSet::new();
            loop {
                ensure!(pages.len() < limits.pages, CatalogError::Limit);
                let raw = fetch(
                    self.transport.clone(),
                    scope,
                    Request::Versions {
                        project: request.project.clone(),
                        games: games.clone(),
                        index,
                    },
                    budget,
                    limits.catalog,
                )
                .await?;
                let retained = parse_resources(
                    normalized_project_bytes
                        .checked_add(raw.0.len() as u64)
                        .ok_or(CatalogError::Limit)?,
                )?;
                let project = project.clone();
                let request = request.clone();
                let tracked = options.tracked.to_vec();
                let remaining = limits.candidates.saturating_sub(count);
                let worker = scope.spawn_blocking(
                    ResourceRequest {
                        jobs: 1,
                        ..retained
                    },
                    retained,
                    move |cancel| {
                        let ((bytes, budget), _permit) = raw.into_parts();
                        let page = parse_page(
                            CatalogScanOptions {
                                mode,
                                tracked: &tracked,
                            },
                            &project,
                            &request,
                            &bytes,
                            index,
                            remaining,
                            &cancel,
                        )?;
                        Ok::<_, anyhow::Error>((page, budget))
                    },
                )?;
                let parsed = scope.accept(worker.wait().await?)?.transpose()?;
                let mut next_budget = None;
                let page = parsed.map(|(page, value)| {
                    next_budget = Some(value);
                    page
                });
                budget = next_budget.expect("parsed page returns its budget");
                count = count.checked_add(page.count).ok_or(CatalogError::Limit)?;
                if let Some(progress) = progress {
                    progress(count);
                }
                if let Some(previous) = total {
                    ensure!(
                        page.total == Some(previous),
                        record_error("pagination.totalCount", RecordInvariant::Pagination)
                    );
                }
                total = page.total;
                let next = page.next;
                let page_index = pages.len();
                for (pin, fingerprint) in &page.seen {
                    ensure!(
                        query_seen.insert(pin.clone()),
                        record_error("id", RecordInvariant::UniqueSelection)
                            .context(selection_context(pin))
                    );
                    if let Some(previous) = seen.insert(pin.clone(), *fingerprint) {
                        ensure!(
                            previous == *fingerprint,
                            record_error("id", RecordInvariant::ConsistentSelection)
                                .context(selection_context(pin))
                        );
                    }
                }
                // Keep admitted pages alive through comparison; never select from a truncated list.
                pages.push(page);
                for (candidate_index, candidate) in pages[page_index].candidates.iter().enumerate()
                {
                    if best.is_none_or(|(p, c)| candidate.rank < pages[p].candidates[c].rank) {
                        best = Some((page_index, candidate_index));
                    }
                }
                match next {
                    Some(value) => index = value,
                    None => break,
                }
            }
        }
        scope.cancellation().check()?;
        budget.check_deadline()?;
        Ok(CatalogScan {
            pages,
            best,
            count,
            budget,
        })
    }
}

async fn fetch(
    transport: transport::CatalogTransport,
    scope: &mut WorkScope,
    request: Request,
    mut budget: transport::RequestBudget,
    limits: CatalogLimits,
) -> Result<RetainedOutput<(Vec<u8>, transport::RequestBudget)>> {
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
            let bytes = match request {
                Request::Project(project) => {
                    let selector = ProjectSelector::canonical(project);
                    transport
                        .project(&selector, &mut budget, &cancel)
                        .await
                        .context(CatalogRequest::ProjectSelector(selector))?
                }
                Request::Versions {
                    project,
                    games,
                    index,
                } => {
                    let context = CatalogRequest::AvailableVersions(project.clone());
                    match project {
                        ProviderProjectId::Modrinth(project) => {
                            let all = games.is_empty();
                            let games = serde_json::to_string(&games)?;
                            let mut query = vec![("include_changelog", "false")];
                            if !all {
                                query.push(("game_versions", games.as_str()));
                            }
                            transport
                                .get(
                                    ProviderKind::Modrinth,
                                    &["project", project.as_str(), "version"],
                                    &query,
                                    &mut budget,
                                    &cancel,
                                )
                                .await
                                .context(context)?
                        }
                        ProviderProjectId::CurseForge(project) => {
                            let index = index.to_string();
                            let mut query = vec![("index", index.as_str()), ("pageSize", "50")];
                            if let Some(game) = games.first() {
                                query.push(("gameVersion", game.as_str()));
                            }
                            transport
                                .get(
                                    ProviderKind::CurseForge,
                                    &["mods", &project.to_string(), "files"],
                                    &query,
                                    &mut budget,
                                    &cancel,
                                )
                                .await
                                .context(context)?
                        }
                    }
                }
            };
            Ok::<_, anyhow::Error>((bytes, budget))
        },
    )?;
    scope.accept(work.wait().await?)?.transpose()
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    index: usize,
    page_size: usize,
    result_count: usize,
    total_count: usize,
}
#[derive(Deserialize)]
struct CurseForgePage {
    data: Vec<Value>,
    pagination: Pagination,
}
fn parse_page(
    options: CatalogScanOptions<'_>,
    project: &CanonicalProject,
    request: &CompatibleRequest,
    bytes: &[u8],
    index: usize,
    maximum: usize,
    cancel: &Cancellation,
) -> Result<Page> {
    let mode = options.mode;
    let (values, next, total) = match project.id {
        ProviderProjectId::Modrinth(_) => (json::<Vec<Value>>(bytes)?, None, None),
        ProviderProjectId::CurseForge(_) => {
            let page: CurseForgePage = json(bytes)?;
            let pagination = page.pagination;
            let end = index
                .checked_add(page.data.len())
                .ok_or(CatalogError::Limit)?;
            ensure!(
                pagination.index == index
                    && pagination.page_size > 0
                    && pagination.page_size <= 50
                    && pagination.result_count == page.data.len()
                    && page.data.len() <= pagination.page_size
                    && end <= pagination.total_count,
                record_error("pagination", RecordInvariant::Pagination)
            );
            ensure!(
                !page.data.is_empty() || end == pagination.total_count,
                record_error("pagination", RecordInvariant::Pagination)
            );
            (
                page.data,
                (end < pagination.total_count).then_some(end),
                Some(pagination.total_count),
            )
        }
    };
    ensure!(values.len() <= maximum, CatalogError::Limit);
    let count = values.len();
    let mut choices = Vec::new();
    let mut observations = Vec::new();
    let mut candidates = Vec::new();
    let mut policy_observation = None;
    let mut compatible: Option<(ObservationRank, SelectionObservation)> = None;
    let mut upstream: Option<(ObservationRank, SelectionObservation)> = None;
    let mut seen = Vec::new();
    for value in values {
        cancel.check()?;
        let (pin, published, channel, available) = match &project.id {
            ProviderProjectId::Modrinth(_) => {
                let pin = project
                    .id
                    .parse_pin(text_field(&value, "id")?)
                    .map_err(|_| record_error("id", RecordInvariant::CanonicalIdentity))?;
                let channel = match text_field(&value, "version_type")? {
                    "release" => ReleaseChannel::Release,
                    "beta" => ReleaseChannel::Beta,
                    "alpha" => ReleaseChannel::Alpha,
                    _ => {
                        return Err(record_error(
                            "version_type",
                            RecordInvariant::RecognizedValue,
                        ));
                    }
                };
                let status = text_field(&value, "status")?;
                ensure!(
                    matches!(
                        status,
                        "listed" | "archived" | "draft" | "unlisted" | "scheduled" | "unknown"
                    ),
                    record_error("status", RecordInvariant::RecognizedValue)
                );
                (
                    pin,
                    text_field(&value, "date_published")?.to_owned(),
                    channel,
                    status == "listed",
                )
            }
            ProviderProjectId::CurseForge(_) => {
                let id = value
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| record_error("id", RecordInvariant::JsonType))?;
                let pin = project
                    .id
                    .parse_pin(&id.to_string())
                    .map_err(|_| record_error("id", RecordInvariant::CanonicalIdentity))?;
                let channel = match value.get("releaseType").and_then(Value::as_u64) {
                    Some(1) => ReleaseChannel::Release,
                    Some(2) => ReleaseChannel::Beta,
                    Some(3) => ReleaseChannel::Alpha,
                    _ => {
                        return Err(record_error(
                            "releaseType",
                            RecordInvariant::RecognizedValue,
                        ));
                    }
                };
                (
                    pin,
                    text_field(&value, "fileDate")?.to_owned(),
                    channel,
                    value
                        .get("isAvailable")
                        .and_then(Value::as_bool)
                        .ok_or_else(|| record_error("isAvailable", RecordInvariant::JsonType))?,
                )
            }
        };
        let pin = ResolvedPin {
            project: project.id.clone(),
            selection: pin,
        };
        let date = OffsetDateTime::parse(&published, &Rfc3339).map_err(|_| {
            record_error(
                if matches!(project.id, ProviderProjectId::Modrinth(_)) {
                    "date_published"
                } else {
                    "fileDate"
                },
                RecordInvariant::Timestamp,
            )
        })?;
        let fingerprint = fingerprint(&project.id, &value)?;
        seen.push((pin.clone(), fingerprint));
        // Unavailable records remain identity observations, not downloadable selections.
        // Providers may omit their payload evidence; that cannot poison an eligible sibling.
        match &project.id {
            ProviderProjectId::Modrinth(id) => ensure!(
                value.get("project_id").and_then(Value::as_str) == Some(id.as_str()),
                identity_error("project_id").context(selection_context(&pin))
            ),
            ProviderProjectId::CurseForge(id) => {
                ensure!(
                    value.get("modId").and_then(Value::as_u64) == Some(id.get()),
                    identity_error("modId").context(selection_context(&pin))
                );
                ensure!(
                    value.get("gameId").and_then(Value::as_u64) == Some(432),
                    identity_error("gameId").context(selection_context(&pin))
                );
            }
        }
        let observation = SelectionObservation {
            pin: pin.clone(),
            published_at: published.clone(),
            channel,
            version: value
                .get("version_number")
                .or_else(|| value.get("displayName"))
                .and_then(Value::as_str)
                .filter(|value| !value.trim().is_empty())
                .map(str::to_owned),
        };
        if options.tracked.contains(&pin) {
            observations.push(observation.clone());
        }
        if !available {
            continue;
        }
        // Catalog identity/runtime metadata is evidence even for other game
        // versions. File-placement admission belongs to eligible candidates and
        // exact selection, not an unrelated historical payload.
        let metadata =
            version_environment(project, &value).with_context(|| selection_context(&pin))?;
        let rank = (0, std::cmp::Reverse(date), pin.clone());
        if upstream.as_ref().is_none_or(|previous| rank < previous.0) {
            upstream = Some((rank, observation.clone()));
        }
        let Some(game) = request
            .game_versions
            .as_slice()
            .iter()
            .position(|game| metadata.game_versions.iter().any(|v| v == game.as_str()))
        else {
            continue;
        };
        if !metadata.kinds.as_slice().contains(&request.kind)
            || !loader_matches(&metadata.loaders, request)
        {
            continue;
        }
        let resolution = match &project.id {
            ProviderProjectId::Modrinth(_) => {
                modrinth::selection(project.clone(), &pin, &serde_json::to_vec(&value)?)
            }
            ProviderProjectId::CurseForge(_) => curseforge::selection(
                project.clone(),
                &pin,
                &serde_json::to_vec(&serde_json::json!({"data":value}))?,
            ),
        }?;
        let rank = (game, std::cmp::Reverse(date), pin.clone());
        if compatible.as_ref().is_none_or(|previous| rank < previous.0) {
            compatible = Some((rank, observation.clone()));
        }
        if matches!(mode, CatalogScanMode::Choose)
            && !(request.releases == ReleasePolicy::StableAndBeta
                && channel == ReleaseChannel::Alpha)
        {
            let preference = match (request.releases, channel) {
                (
                    ReleasePolicy::PreferStable | ReleasePolicy::StableOnly,
                    ReleaseChannel::Beta | ReleaseChannel::Alpha,
                ) => 1,
                _ => 0,
            };
            choices.push((
                (preference, game, std::cmp::Reverse(date), pin.clone()),
                observation.clone(),
            ));
        }
        let channel_rank = match (request.releases, channel) {
            (ReleasePolicy::StableAndBeta, ReleaseChannel::Alpha) => continue,
            (ReleasePolicy::StableOnly, ReleaseChannel::Beta | ReleaseChannel::Alpha) => continue,
            (ReleasePolicy::PreferStable, ReleaseChannel::Beta | ReleaseChannel::Alpha) => 1,
            _ => 0,
        };
        let candidate = Candidate {
            rank: (channel_rank, game, std::cmp::Reverse(date), pin),
            selected: CompatibleSelection {
                kind: request.kind,
                resolution,
                channel,
                published_at: published,
                matched_game: request.game_versions.as_slice()[game].clone(),
            },
        };
        if candidates
            .first()
            .is_none_or(|previous: &Candidate| candidate.rank < previous.rank)
        {
            candidates.clear();
            candidates.push(candidate);
            policy_observation = Some(observation);
        }
    }
    Ok(Page {
        observations,
        choices,
        candidates,
        policy_observation,
        compatible,
        upstream,
        seen,
        count,
        next,
        total,
    })
}
fn project_storage(project: &CanonicalProject) -> Result<u64> {
    [
        Some(project.slug.as_str()),
        Some(project.title.as_str()),
        project.environment.version.as_deref(),
        project.environment.client.as_deref(),
        project.environment.server.as_deref(),
    ]
    .into_iter()
    .flatten()
    .try_fold(1024u64, |sum, value| {
        sum.checked_add(value.len() as u64)
            .ok_or_else(|| CatalogError::Limit.into())
    })
}
fn text_field<'a>(value: &'a Value, name: &'static str) -> Result<&'a str> {
    value
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| record_error(name, RecordInvariant::JsonType))
}
struct VersionEnvironment {
    kinds: NonEmpty<ContentKind>,
    game_versions: Vec<String>,
    loaders: Vec<String>,
}
fn version_environment(project: &CanonicalProject, value: &Value) -> Result<VersionEnvironment> {
    let strings = |field: &'static str| -> Result<Vec<String>> {
        value
            .get(field)
            .and_then(Value::as_array)
            .ok_or_else(|| record_error(field, RecordInvariant::JsonType))?
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| record_error(field, RecordInvariant::JsonType))
            })
            .collect()
    };
    let (game_versions, loaders) = match project.id {
        ProviderProjectId::Modrinth(_) => (strings("game_versions")?, strings("loaders")?),
        ProviderProjectId::CurseForge(_) => {
            let versions = strings("gameVersions")?;
            let loaders = curseforge::loader_labels(&versions);
            (versions, loaders)
        }
    };
    let kinds = if matches!(project.id, ProviderProjectId::Modrinth(_)) {
        modrinth::version_kinds(project, &loaders)?
    } else {
        project.kinds.clone()
    };
    Ok(VersionEnvironment {
        kinds,
        game_versions,
        loaders,
    })
}
pub(super) fn loader_matches(loaders: &[String], request: &CompatibleRequest) -> bool {
    match request.kind {
        ContentKind::Mod => {
            let loader = match request.loader {
                LoaderKind::Vanilla => return false,
                LoaderKind::Fabric => "fabric",
                LoaderKind::Quilt => "quilt",
                LoaderKind::Forge => "forge",
                LoaderKind::NeoForge => "neoforge",
            };
            loaders.iter().any(|value| value == loader)
        }
        // Game-specific files are not rejected merely because the pack uses a mod loader.
        // Shader backend/environment facts remain visible for the planner's placement decisions.
        ContentKind::ResourcePack
        | ContentKind::ShaderPack
        | ContentKind::DataPack
        | ContentKind::World => true,
        ContentKind::Config | ContentKind::OtherFile => false,
    }
}
fn fingerprint(project: &ProviderProjectId, value: &Value) -> Result<[u8; 32]> {
    // Ignore changing download/popularity counts; retain all selection and file declarations.
    let fields: &[&str] = match project {
        ProviderProjectId::Modrinth(_) => &[
            "id",
            "project_id",
            "files",
            "game_versions",
            "loaders",
            "environment",
            "dependencies",
            "date_published",
            "version_type",
            "status",
        ],
        ProviderProjectId::CurseForge(_) => &[
            "id",
            "gameId",
            "modId",
            "fileName",
            "fileLength",
            "downloadUrl",
            "hashes",
            "gameVersions",
            "dependencies",
            "fileDate",
            "releaseType",
            "isAvailable",
        ],
    };
    let selected: BTreeMap<_, _> = fields
        .iter()
        .map(|name| (*name, value.get(*name)))
        .collect();
    Ok(Sha256::digest(serde_json::to_vec(&selected)?).into())
}
#[cfg(test)]
mod tests;
