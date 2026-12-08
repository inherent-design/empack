//! Provider diagnostics retain validated request identity and safe record fields.
use super::CatalogError;
use anyhow::Result;
use serde::Serialize;

/// Validated request inputs, distinct from untrusted provider response content.
/// An exact selection remains named even if its preceding project request fails.
#[derive(Debug, Clone)]
pub enum CatalogRequest {
    ProjectSelector(super::ProjectSelector),
    Project(super::ResolvedPin),
    AvailableVersions(super::ProviderProjectId),
    Selection(super::ResolvedPin),
    UnownedSelection(super::PinSelector),
}
impl CatalogRequest {
    pub(in crate::engine) fn identity(&self) -> String {
        use empack_core::{
            identity::{PinSelector, ProviderProjectId},
            model::ProviderKind,
        };
        let selected = |pin: &PinSelector| match pin {
            PinSelector::ModrinthVersion(id) => id.to_string(),
            PinSelector::CurseForgeFile(id) => id.to_string(),
        };
        match self {
            Self::AvailableVersions(project) => {
                Self::ProjectSelector(super::ProjectSelector::canonical(project.clone())).identity()
            }
            Self::ProjectSelector(selector) => format!(
                "{}:{}",
                match selector.provider() {
                    ProviderKind::Modrinth => "modrinth",
                    ProviderKind::CurseForge => "curseforge",
                },
                selector.value()
            ),
            Self::Project(pin) | Self::Selection(pin) => format!(
                "{}:{}@{}",
                match pin.project {
                    ProviderProjectId::Modrinth(_) => "modrinth",
                    ProviderProjectId::CurseForge(_) => "curseforge",
                },
                pin.project,
                selected(&pin.selection)
            ),
            Self::UnownedSelection(pin) => format!(
                "{}:selection@{}",
                match pin {
                    PinSelector::ModrinthVersion(_) => "modrinth",
                    PinSelector::CurseForgeFile(_) => "curseforge",
                },
                selected(pin)
            ),
        }
    }
    pub(in crate::engine) fn record(&self) -> &'static str {
        match self {
            Self::ProjectSelector(_) | Self::Project(_) => "provider project metadata",
            Self::Selection(_) | Self::UnownedSelection(_) => "provider selection metadata",
            Self::AvailableVersions(_) => "provider available-version metadata",
        }
    }
}
impl std::fmt::Display for CatalogRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Could not read {} for {}",
            self.record(),
            self.identity()
        )
    }
}
impl std::error::Error for CatalogRequest {}

/// Enrich a protective file-binding refusal without retaining provider leases or locators.
pub(super) fn file_binding_error(
    error: anyhow::Error,
    key: &empack_core::model::DependencyKey,
    pin: &super::ResolvedPin,
    requested: &str,
    literal: bool,
    files: &[super::ProviderFile],
) -> anyhow::Error {
    use crate::engine::diagnostics::*;
    let mut diagnostic = Diagnostic::from_error(&error, DiagnosticPhase::Preparation);
    diagnostic.object = Some(format!(
        "dependency {} ({})",
        key.as_str(),
        CatalogRequest::Selection(pin.clone()).identity()
    ));
    diagnostic.expected = Some(format!(
        "{} {requested}; review file placement in empack.bindings.yml or empack.yml",
        if literal {
            "exact filename"
        } else {
            "file selector"
        }
    ));
    let mut observed = files
        .iter()
        .take(8)
        .map(|file| file.filename.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if files.len() > 8 {
        observed.push_str(&format!("; {} more files", files.len() - 8));
    }
    diagnostic.observed = Some(format!("available filenames: {observed}"));
    error.context(diagnostic)
}

/// A failed required lookup retains its actual parent and attempted filters. The
/// requested child is not thereby an acquired artifact or a selected project key.
pub(super) fn required_lookup_error(
    error: anyhow::Error,
    parent: &super::ResolvedPin,
    dependency: &super::ProviderDependency,
    request: &super::ClosureRequest,
) -> anyhow::Error {
    use crate::engine::diagnostics::*;
    use empack_core::model::LoaderKind;
    let mut diagnostic = Diagnostic::from_error(&error, DiagnosticPhase::Preparation);
    if matches!(
        error.downcast_ref::<CatalogError>(),
        Some(CatalogError::NoCompatibleSelection)
    ) {
        diagnostic.code = DiagnosticCode::DependencyResolutionRequired;
    }
    let child = dependency.project.as_ref().map(|project| {
        CatalogRequest::ProjectSelector(super::ProjectSelector::canonical(project.clone()))
            .identity()
    });
    let pin = dependency
        .pin
        .as_ref()
        .map(|pin| CatalogRequest::UnownedSelection(pin.clone()).identity());
    let child = child.into_iter().chain(pin).collect::<Vec<_>>().join(" / ");
    let detail = diagnostic.object.take();
    let mut object = format!(
        "required {child} from {}",
        CatalogRequest::Selection(parent.clone()).identity()
    );
    if let Some(detail) = detail {
        object.push_str(&format!("; {detail}"));
    }
    diagnostic.object = Some(object);
    let loader = match request.loader {
        LoaderKind::Vanilla => "vanilla",
        LoaderKind::Fabric => "fabric",
        LoaderKind::Quilt => "quilt",
        LoaderKind::Forge => "forge",
        LoaderKind::NeoForge => "neoforge",
    };
    let games = request
        .game_versions
        .as_slice()
        .iter()
        .map(|game| game.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    diagnostic.required_dependency = Some(RequiredDependencyLookup {
        required: child,
        from: CatalogRequest::Selection(parent.clone()).identity(),
        game_versions: request
            .game_versions
            .as_slice()
            .iter()
            .map(|game| game.as_str().to_owned())
            .collect(),
        loader: loader.into(),
        releases: request.releases.as_str().into(),
    });
    let mut expected = format!(
        "Minecraft {games}; loader {loader}; releases {}",
        request.releases.as_str()
    );
    if let Some(detail) = diagnostic.expected.take() {
        expected.push_str(&format!("; {detail}"));
    }
    diagnostic.expected = Some(expected);
    if diagnostic.observed.is_none() {
        diagnostic.observed = error
            .downcast_ref::<CatalogError>()
            .map(|cause| cause.code().to_owned());
    }
    error.context(diagnostic)
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecordInvariant {
    NonEmpty,
    AtMostOnePrimary,
    UniqueFilename,
    UniqueSelection,
    ConsistentSelection,
    Pagination,
    PortableFilename,
    DownloadLocator,
    DigestSet,
    RecognizedValue,
    CanonicalIdentity,
    Timestamp,
    JsonSyntax,
    JsonType,
}
impl std::fmt::Display for RecordInvariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NonEmpty => "at least one value is required",
            Self::AtMostOnePrimary => "at most one file may be primary",
            Self::UniqueFilename => "file names must be unique within a version",
            Self::UniqueSelection => {
                "selection identities must not repeat within one catalog query"
            }
            Self::ConsistentSelection => {
                "one selection must have consistent evidence across queries"
            }
            Self::Pagination => "page counts, indices and totals must remain consistent",
            Self::PortableFilename => "a file name must be one portable path component",
            Self::DownloadLocator => {
                "a download must be an admitted HTTPS locator without credentials or fragment"
            }
            Self::DigestSet => "a nonempty supported digest set with valid encodings is required",
            Self::RecognizedValue => "a supported value with the required type is required",
            Self::CanonicalIdentity => "canonical project and selection identities must agree",
            Self::Timestamp => "a valid RFC3339 publication timestamp is required",
            Self::JsonSyntax => "complete valid JSON is required",
            Self::JsonType => "a required field is missing or has the wrong type",
        })
    }
}

#[derive(Debug, Clone, thiserror::Error, Serialize)]
#[error("Provider field {field}: {invariant}")]
pub struct ProviderRecordProblem {
    pub field: String,
    pub invariant: RecordInvariant,
}
pub(super) fn record_error(field: impl Into<String>, invariant: RecordInvariant) -> anyhow::Error {
    anyhow::Error::new(CatalogError::InvalidRecord).context(ProviderRecordProblem {
        field: field.into(),
        invariant,
    })
}

pub(super) fn identity_error(field: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(CatalogError::Identity).context(ProviderRecordProblem {
        field: field.into(),
        invariant: RecordInvariant::CanonicalIdentity,
    })
}
pub(super) fn selection_context(pin: &super::ResolvedPin) -> String {
    match (&pin.project, &pin.selection) {
        (
            empack_core::identity::ProviderProjectId::Modrinth(project),
            empack_core::identity::PinSelector::ModrinthVersion(version),
        ) => format!("Invalid Modrinth version {version} in project {project}"),
        (
            empack_core::identity::ProviderProjectId::CurseForge(project),
            empack_core::identity::PinSelector::CurseForgeFile(file),
        ) => format!("Invalid CurseForge file {file} in project {project}"),
        _ => "Provider project and selection use different namespaces".into(),
    }
}

// Struct field names are known schema symbols. Dynamic map keys are not safe
// diagnostic text: even an erroneous hash-algorithm key could contain a secret URL.
fn safe_field(path: &serde_path_to_error::Path) -> String {
    use serde_path_to_error::Segment;
    const FIELDS: &[&str] = &[
        "data",
        "id",
        "project_id",
        "slug",
        "title",
        "name",
        "project_type",
        "loaders",
        "client_side",
        "server_side",
        "files",
        "filename",
        "primary",
        "hashes",
        "url",
        "size",
        "file_type",
        "game_versions",
        "environment",
        "dependencies",
        "version_id",
        "file_name",
        "dependency_type",
        "gameId",
        "classId",
        "modId",
        "fileName",
        "fileLength",
        "downloadUrl",
        "gameVersions",
        "algo",
        "value",
        "relationType",
        "hits",
        "offset",
        "limit",
        "pagination",
        "index",
        "pageSize",
        "resultCount",
        "totalCount",
        "releaseType",
        "fileDate",
        "isAvailable",
        "version_number",
        "version_type",
        "date_published",
        "status",
    ];
    let mut field = String::new();
    for segment in path.iter().take(16) {
        match segment {
            Segment::Seq { index } => field.push_str(&format!("[{index}]")),
            Segment::Map { key } if FIELDS.contains(&key.as_str()) => {
                if !field.is_empty() {
                    field.push('.');
                }
                field.push_str(key);
            }
            _ => field.push_str("[entry]"),
        }
    }
    if field.is_empty() { "$".into() } else { field }
}
pub(super) fn json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let mut decoder = serde_json::Deserializer::from_slice(bytes);
    let value = serde_path_to_error::deserialize(&mut decoder).map_err(|error| {
        let invariant = match error.inner().classify() {
            serde_json::error::Category::Data => RecordInvariant::JsonType,
            _ => RecordInvariant::JsonSyntax,
        };
        record_error(safe_field(error.path()), invariant)
    })?;
    // The path adapter parses one value; keep serde_json::from_slice's strict
    // refusal of trailing input. Neither error's value-bearing message is retained.
    decoder
        .end()
        .map_err(|_| record_error("$", RecordInvariant::JsonSyntax))?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_json_errors_identify_fields_without_echoing_values_or_map_keys() {
        #[derive(serde::Deserialize)]
        struct Input {
            files: Vec<File>,
        }
        #[derive(serde::Deserialize)]
        struct File {
            size: u64,
            hashes: std::collections::BTreeMap<String, String>,
        }
        let invalid = [
            (br#"{"files":[{"size":"https://user:secret@example.com/a?key=secret","hashes":{}}]}"#.as_slice(), "files[0].size"),
            (br#"{"files":[{"size":1,"hashes":{"https://example.com/?token=secret":7}}]}"#.as_slice(), "files[0].hashes[entry]"),
        ];
        for (bytes, field) in invalid {
            let error = json::<Input>(bytes).err().unwrap();
            assert!(error.is::<CatalogError>());
            assert_eq!(
                error.downcast_ref::<ProviderRecordProblem>().unwrap().field,
                field
            );
            let text = format!("{error:#}");
            assert!(
                !text.contains("secret") && !text.contains("https://"),
                "{text}"
            );
        }
        let value: Input = json(br#"{"files":[{"size":1,"hashes":{"sha1":"safe"}}]}"#).unwrap();
        assert_eq!(value.files[0].size, 1);
        assert_eq!(value.files[0].hashes["sha1"], "safe");
        assert!(json::<serde_json::Value>(br#"{} {"token":"secret"}"#).is_err());
    }
}
