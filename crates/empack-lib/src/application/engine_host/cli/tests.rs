use super::*;
use crate::{
    application::{
        InitArgs,
        session_mocks::{MockCommandSession, MockConfigProvider, MockInvocationProvider},
    },
    engine::documents::DocumentCodec,
};
use serde_json::json;
use sha2::{Digest, Sha512};
use std::{collections::BTreeMap, fs};

pub(super) fn session(root: &Path, dry: bool) -> MockCommandSession {
    MockCommandSession::new()
        .with_invocation(MockInvocationProvider::new().with_current_dir(root.into()))
        .with_config(MockConfigProvider::new(AppConfig {
            workdir: Some("project".into()),
            state_dir: Some("state".into()),
            cache_dir: Some("cache".into()),
            yes: true,
            dry_run: dry,
            curseforge_api_client_key: None,
            ..Default::default()
        }))
}
pub(super) async fn fixture(root: &Path) {
    fs::create_dir(root.join("project")).unwrap();
    initialize(
        &session(root, false),
        &InitArgs {
            mc_version: Some("1.21.1".into()),
            modloader: Some("fabric".into()),
            loader_version: Some("0.16.14".into()),
            pack_name: Some("Frontend Pack".into()),
            pack_version: Some("1.0".into()),
            author: Some("Tester".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}
fn options(value: &str) -> AddOptions {
    AddOptions {
        inputs: vec![value.into()],
        platform: Some(SearchPlatform::Modrinth),
        kind: None,
        version_id: Some("RootVer1".into()),
        file_id: None,
        file_plan: None,
        download_as_local: false,
        continue_independent: false,
    }
}
pub(super) fn project(root: &Path) -> ResolvedProject {
    let intent = crate::testing::read_authoring(&root.join("project/empack.yml")).unwrap();
    DocumentCodec
        .decode_lock(
            &fs::read(root.join("project/empack.lock")).unwrap(),
            &intent,
            "test",
        )
        .unwrap()
}
#[test]
fn pin_and_source_validation_never_reinterprets_invalid_input() {
    let mut selected = options("renderer");
    selected.inputs.push("another".into());
    assert!(selected.pin().is_err());
    selected.inputs.pop();
    selected.file_id = Some("123".into());
    assert!(selected.pin().is_err());
    selected.file_id = None;
    selected.platform = Some(SearchPlatform::Curseforge);
    assert!(selected.pin().is_err());
    let root = tempfile::tempdir().unwrap();
    for value in [
        "missing.jar",
        "./missing",
        "https://example.invalid/mod.jar?token=secret",
        "http://example.invalid/mod.jar",
    ] {
        assert!(files::classify(root.path(), value, false).is_err());
    }
    fs::create_dir(root.path().join("directory")).unwrap();
    assert!(files::classify(root.path(), "directory", false).is_err());
    assert!(
        files::classify(root.path(), "renderer", false)
            .unwrap()
            .is_none()
    );
    assert!(
        ProjectSelector::parse(ProviderKind::Modrinth, "https://modrinth.com/nope/renderer")
            .is_err()
    );
}
#[tokio::test]
async fn headless_search_and_conflicting_provider_url_preserve_entire_project() {
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let before = crate::test_support::file_bytes(root.path());
    let mut selected = options("renderer");
    selected.platform = None;
    selected.version_id = None;
    let error = add(&session(root.path(), false), selected)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("deliberate choice"));
    let mut selected = options("https://curseforge.com/minecraft/mc-mods/renderer");
    selected.platform = None;
    assert!(
        add(&session(root.path(), false), selected)
            .await
            .unwrap_err()
            .to_string()
            .contains("conflicts")
    );
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
}
#[tokio::test]
async fn all_update_visibility_uses_the_callers_scope_without_changing_selection_or_json() {
    let mut server = mockito::Server::new_async().await;
    for selector in ["renderer", "Root0001"] {
        server.mock("GET", format!("/project/{selector}").as_str())
            .with_body(json!({"id":"Root0001","slug":"renderer","title":"Renderer","project_type":"mod","loaders":["fabric"]}).to_string())
            .create_async().await;
    }
    let version = json!({"id":"RootVer1","project_id":"Root0001","version_number":"1.0","game_versions":["1.21.1"],"loaders":["fabric"],
        "files":[{"filename":"renderer.jar","primary":true,"size":7,"hashes":{"sha512":empack_core::digest::ExpectedDigest::Sha512(Sha512::digest(b"payload").into()).hex()},"url":"https://example.invalid/renderer.jar"}],
        "dependencies":[],"date_published":"2026-01-01T00:00:00Z","status":"listed","version_type":"release"});
    server
        .mock("GET", "/version/RootVer1")
        .with_body(version.to_string())
        .create_async()
        .await;
    server
        .mock("GET", "/project/Root0001/version")
        .match_query(mockito::Matcher::Any)
        .with_body(json!([version]).to_string())
        .create_async()
        .await;
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let mut add_options = options("renderer");
    add_options.version_id = None;
    add_with_catalog(
        &session(root.path(), false),
        add_options,
        ProviderCatalog::for_loopback_tests(&server.url(), None),
    )
    .await
    .unwrap();
    let key = project(root.path())
        .intent()
        .roots
        .keys()
        .next()
        .unwrap()
        .as_str()
        .to_owned();
    let before = crate::test_support::file_bytes(root.path());
    let provider_endpoint = server.url();
    let services = || dependencies::AdditionServices {
        catalog: ProviderCatalog::for_loopback_tests(&provider_endpoint, None),
        transport: HttpAcquisition::for_loopback_tests(),
        files: DirectFileLimits::default(),
    };
    for details in [false, true] {
        for (all, held, visible) in [
            (true, false, false),
            (true, true, true),
            (false, false, true),
        ] {
            let host = session(root.path(), false);
            let mut config = host.config().app_config().clone();
            config.details = details;
            let (host, messages) = host
                .with_config(crate::application::session_mocks::MockConfigProvider::new(
                    config,
                ))
                .record_status_messages();
            super::update::update_with_services(
                &host,
                crate::application::cli::UpdateArgs {
                    all,
                    held,
                    dependencies: if all { vec![] } else { vec![key.clone()] },
                    ..Default::default()
                },
                services(),
            )
            .await
            .unwrap();
            let text = messages.lock().unwrap().join("\n");
            assert_eq!(
                text.contains("HELD Renderer"),
                visible,
                "all={all}, held={held}, details={details}: {text}"
            );
            assert_eq!(crate::test_support::file_bytes(root.path()), before);
        }
    }
    let (host, messages) = session(root.path(), false).record_status_messages();
    super::update::update_with_services(
        &host,
        crate::application::cli::UpdateArgs {
            all: true,
            json: true,
            ..Default::default()
        },
        services(),
    )
    .await
    .unwrap();
    let reports: Vec<serde_json::Value> = messages
        .lock()
        .unwrap()
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect();
    assert_eq!(reports.len(), 1);
    assert_eq!(
        reports[0]["discovery"]["dependencies"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
    let locked = project(root.path()).lock().clone();
    for pinned in [true, false] {
        let (host, messages) = session(root.path(), false).record_status_messages();
        super::manifest::pin(&host, vec![key.clone()], pinned)
            .await
            .unwrap();
        let text = messages.lock().unwrap().join("\n");
        assert!(
            text.contains(if pinned {
                "PIN Renderer"
            } else {
                "UNPIN Renderer"
            }),
            "{text}"
        );
        assert!(
            text.contains("Version: modrinth:Root0001@RootVer1"),
            "{text}"
        );
        if !pinned {
            assert!(
                text.contains("Preference for future updates: Stable + beta"),
                "{text}"
            );
        }
        let current = project(root.path());
        assert_eq!(current.lock().dependencies, locked.dependencies);
        assert_eq!(current.lock().required_edges, locked.required_edges);
        assert_eq!(current.lock().coverage, locked.coverage);
        assert!(
            !root.path().join("project/pack/mods/renderer.jar").exists(),
            "pin intent must not materialize a deferred file"
        );
    }
    // Exercise actual catalog -> engine report -> CLI adapter for identities
    // outside the ranked summaries, and an intentionally older stable choice.
    for older in [false, true] {
        let mut current = version.clone();
        current["version_type"] = json!("beta");
        let mut selected = version.clone();
        selected["id"] = json!("RootVer2");
        selected["version_number"] = json!("Selected release");
        selected["date_published"] = json!(if older {
            "2025-01-01T00:00:00Z"
        } else {
            "2027-01-01T00:00:00Z"
        });
        let mut upstream = version.clone();
        upstream["id"] = json!("RootVer3");
        upstream["version_number"] = json!("Another game version");
        upstream["date_published"] = json!("2030-01-01T00:00:00Z");
        upstream["game_versions"] = json!(["1.99.0"]);
        server
            .mock("GET", "/version/RootVer2")
            .with_body(selected.to_string())
            .create_async()
            .await;
        server
            .mock("GET", "/project/Root0001/version")
            .match_query(mockito::Matcher::Any)
            .with_body(json!([current, selected, upstream]).to_string())
            .create_async()
            .await;
        let before = crate::test_support::file_bytes(root.path());
        for json_output in [false, true] {
            let (host, messages) = session(root.path(), false).record_status_messages();
            super::update::update_with_services(
                &host,
                crate::application::cli::UpdateArgs {
                    all: true,
                    json: json_output,
                    release_policy: Some(crate::application::cli::CliReleasePolicy::PreferStable),
                    ..Default::default()
                },
                services(),
            )
            .await
            .unwrap();
            let messages = messages.lock().unwrap();
            let text = messages.join("\n");
            if json_output {
                let reports: Vec<serde_json::Value> = messages
                    .iter()
                    .filter_map(|m| serde_json::from_str(m).ok())
                    .collect();
                assert_eq!(reports.len(), 1);
                let row = &reports[0]["discovery"]["dependencies"][0];
                assert_eq!(row["current"]["version"], "1.0");
                assert_eq!(row["current"]["published_at"], "2026-01-01T00:00:00Z");
                assert_eq!(row["current"]["channel"], "beta");
                assert_eq!(row["permitted"]["selection"], "RootVer2");
                assert_eq!(row["permitted"]["version"], "Selected release");
            } else {
                assert!(
                    text.contains("Current: 1.0 (modrinth:Root0001@RootVer1)"),
                    "{text}"
                );
                assert!(
                    text.contains("Selected: Selected release (modrinth:Root0001@RootVer2)"),
                    "{text}"
                );
                assert_eq!(text.contains("CHANGE Renderer"), older, "{text}");
                assert_eq!(text.contains("UPDATE Renderer"), !older, "{text}");
                assert!(text.contains("Selected version URL:"), "{text}");
                if older {
                    assert!(
                        text.contains("Version preference: Prefer stable releases (this command)"),
                        "{text}"
                    );
                }
            }
            assert_eq!(crate::test_support::file_bytes(root.path()), before);
        }
    }
    redirected_catalog_progress(&mut server, root.path(), &version).await;
}

// Exercise real HTTP catalog and closure work through the CLI adapter. The
// recorder forwards plain progress to the actual provider; it is not a product
// stdout/stderr receipt or a fabricated sequence of progress events.
async fn redirected_catalog_progress(
    server: &mut mockito::ServerGuard,
    root: &Path,
    first: &serde_json::Value,
) {
    let mut second = first.clone();
    second["id"] = json!("RootVer4");
    second["project_id"] = json!("Root0002");
    second["files"][0]["filename"] = json!("second.jar");
    for selector in ["second", "Root0002"] {
        server.mock("GET", format!("/project/{selector}").as_str())
            .with_body(json!({"id":"Root0002","slug":"second","title":"Second","project_type":"mod","loaders":["fabric"]}).to_string())
            .create_async().await;
    }
    server
        .mock("GET", "/version/RootVer4")
        .with_body(second.to_string())
        .create_async()
        .await;
    let endpoint = server.url();
    let mut selected = options("second");
    selected.version_id = Some("RootVer4".into());
    add_with_catalog(
        &session(root, false),
        selected,
        ProviderCatalog::for_loopback_tests(&endpoint, None),
    )
    .await
    .unwrap();
    server
        .mock("GET", "/project/Root0001/version")
        .match_query(mockito::Matcher::Any)
        .with_body(json!([first]).to_string())
        .create_async()
        .await;
    let exact = second.to_string();
    server
        .mock("GET", "/version/RootVer4")
        .with_chunked_body(move |writer| {
            std::thread::sleep(std::time::Duration::from_millis(150));
            writer.write_all(exact.as_bytes())
        })
        .create_async()
        .await;
    let body = json!([second]).to_string();
    let delayed = server
        .mock("GET", "/project/Root0002/version")
        .match_query(mockito::Matcher::Any)
        .expect(3)
        .with_chunked_body(move |writer| {
            std::thread::sleep(std::time::Duration::from_millis(5300));
            writer.write_all(body.as_bytes())
        })
        .create_async()
        .await;
    let before = crate::test_support::file_bytes(root);
    for (quiet, deadline) in [(false, 300), (true, 300), (false, 1)] {
        let host = session(root, false);
        let mut config = host.config().app_config().clone();
        config.net_timeout = deadline;
        let (host, progress) = host
            .with_config(MockConfigProvider::new(config))
            .record_progress_messages();
        let (host, reports) = host.record_status_messages();
        let result = super::update::update_with_services(
            &host,
            crate::application::cli::UpdateArgs {
                all: true,
                json: true,
                quiet,
                ..Default::default()
            },
            dependencies::AdditionServices {
                catalog: ProviderCatalog::for_loopback_tests(&endpoint, None),
                transport: HttpAcquisition::for_loopback_tests(),
                files: DirectFileLimits::default(),
            },
        )
        .await;
        assert_eq!(result.is_err(), deadline == 1);
        let messages = progress.lock().unwrap();
        if quiet {
            assert!(messages.is_empty(), "{messages:?}");
        } else {
            assert!(
                messages
                    .iter()
                    .any(|m| m.contains("Checking dependency ") && m.contains("of 2:")),
                "{messages:?}"
            );
            if deadline != 1 {
                assert!(
                    messages
                        .iter()
                        .any(|m| m.contains("Checking dependency 2 of 2")),
                    "{messages:?}"
                );
                assert!(
                    messages
                        .iter()
                        .any(|m| m.contains("Checking dependency requirements")),
                    "{messages:?}"
                );
            }
            assert!(messages.len() <= 12, "Unbounded progress: {messages:?}");
        }
        let reports = reports.lock().unwrap();
        let documents: Vec<serde_json::Value> = reports
            .iter()
            .filter_map(|m| serde_json::from_str(m).ok())
            .collect();
        assert_eq!(documents.len(), 1, "{reports:?}");
        assert_eq!(documents[0]["discovery"]["complete"], deadline != 1);
        assert_eq!(
            documents[0]["discovery"]["dependencies"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(
            !reports.iter().any(|m| m.starts_with("Checking dependency")),
            "Progress entered report output"
        );
        assert_eq!(crate::test_support::file_bytes(root), before);
    }
    delayed.assert_async().await;
}

#[tokio::test]
async fn slug_id_and_url_persist_one_canonical_identity_and_sync_twice_without_changes() {
    let mut server = mockito::Server::new_async().await;
    for selector in ["renderer", "Root0001"] {
        server.mock("GET", format!("/project/{selector}").as_str())
            .with_body(json!({"id":"Root0001","slug":"renderer","title":"Renderer","project_type":"mod","loaders":["fabric"]}).to_string())
            .create_async().await;
    }
    let version = json!({
        "id":"RootVer1","project_id":"Root0001","game_versions":["1.21.1"],"loaders":["fabric"],
        "files":[{"filename":"renderer.jar","primary":true,"size":7,"hashes":{
            "sha1":"f07e5a815613c5abeddc4b682247a4c42d8a95df",
            "sha512":empack_core::digest::ExpectedDigest::Sha512(Sha512::digest(b"payload").into()).hex()},
            "url":"https://example.invalid/renderer.jar"}],"dependencies":[],
        "date_published":"2026-01-01T00:00:00Z","status":"listed","version_type":"release"
    });
    server
        .mock("GET", "/version/RootVer1")
        .with_body(version.to_string())
        .create_async()
        .await;
    let catalog_page = server
        .mock("GET", "/project/Root0001/version")
        .match_query(mockito::Matcher::Any)
        .with_body(json!([version]).to_string())
        .expect(3)
        .create_async()
        .await;
    let mut prior: Option<empack_core::model::ResolutionLock> = None;
    for input in ["renderer", "Root0001", "https://modrinth.com/mod/renderer"] {
        let root = tempfile::tempdir().unwrap();
        fixture(root.path()).await;
        let before = crate::test_support::file_bytes(root.path());
        add_with_catalog(
            &session(root.path(), true),
            options(input),
            ProviderCatalog::for_loopback_tests(&server.url(), None),
        )
        .await
        .unwrap();
        assert_eq!(crate::test_support::file_bytes(root.path()), before);
        add_with_catalog(
            &session(root.path(), false),
            options(input),
            ProviderCatalog::for_loopback_tests(&server.url(), None),
        )
        .await
        .unwrap();
        let current = project(root.path()).lock().clone();
        let dependency = current.dependencies.values().next().unwrap();
        assert_eq!(
            dependency.source_selector.as_ref().unwrap().value(),
            if input == "Root0001" {
                "Root0001"
            } else {
                "renderer"
            }
        );
        if let Some(mut expected) = prior {
            // Independently initialized packs have distinct IDs and semantic revisions.
            assert_ne!(current.intent_revision, expected.intent_revision);
            expected.intent_revision = current.intent_revision;
            // Request spelling is retained independently of canonical selection and content.
            for (key, dependency) in &mut expected.dependencies {
                dependency.source_selector = current.dependencies[key].source_selector.clone();
            }
            assert_eq!(current, expected);
        }
        prior = Some(current);
        let keys = project(root.path())
            .intent()
            .roots
            .keys()
            .map(|key| key.as_str().to_owned())
            .collect();
        let intent_before = fs::read(root.path().join("project/empack.yml")).unwrap();
        let catalog = ProviderCatalog::for_loopback_tests(&server.url(), None);
        update::update_with_services(
            &session(root.path(), false),
            crate::application::cli::UpdateArgs {
                dependencies: keys,
                apply: true,
                ..Default::default()
            },
            dependencies::AdditionServices {
                transport: catalog.configure_acquisition(HttpAcquisition::new().unwrap()),
                catalog,
                files: DirectFileLimits::default(),
            },
        )
        .await
        .unwrap();
        assert_eq!(
            fs::read(root.path().join("project/empack.yml")).unwrap(),
            intent_before
        );
        assert_eq!(project(root.path()).lock(), prior.as_ref().unwrap());
        let before = crate::test_support::file_bytes(&root.path().join("project"));
        for _ in 0..2 {
            synchronize(&session(root.path(), false), false)
                .await
                .unwrap();
        }
        assert_eq!(
            crate::test_support::file_bytes(&root.path().join("project")),
            before
        );
    }
    catalog_page.assert_async().await;
}

#[tokio::test]
async fn direct_cli_files_publish_together_and_failed_member_keeps_previous_tree() {
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    archive
        .start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    archive
        .write_all(br#"{"schemaVersion":1,"id":"fixture","version":"1"}"#)
        .unwrap();
    let bytes = archive.finish().unwrap().into_inner();
    fs::write(root.path().join("fixture.jar"), &bytes).unwrap();
    fs::write(root.path().join("broken.jar"), b"not an archive").unwrap();
    let mut selected = options("fixture.jar");
    selected.platform = None;
    selected.version_id = None;
    selected.inputs.push("broken.jar".into());
    let before = crate::test_support::file_bytes(root.path());
    assert!(add(&session(root.path(), false), selected).await.is_err());
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
    let mut selected = options("fixture.jar");
    selected.platform = None;
    selected.version_id = None;
    add(&session(root.path(), false), selected).await.unwrap();
    assert_eq!(
        fs::read(root.path().join("project/pack/mods/fixture.jar")).unwrap(),
        bytes
    );
    assert_eq!(project(root.path()).intent().roots.len(), 1);
}

#[tokio::test]
async fn reviewed_update_pin_changes_only_the_named_author_selection() {
    use empack_core::{digest::ExpectedDigest, identity::*, model::*};
    let mut server = mockito::Server::new_async().await;
    for selector in ["renderer", "Root0001"] {
        server.mock("GET", format!("/project/{selector}").as_str())
            .with_body(json!({"id":"Root0001","slug":"renderer","title":"Renderer","project_type":"mod","loaders":["fabric"]}).to_string())
            .create_async().await;
    }
    let mut listed = Vec::new();
    for (version, payload) in [("RootVer1", b"payload"), ("RootVer2", b"updated")] {
        let record = json!({
            "id":version,"project_id":"Root0001","game_versions":["1.21.1"],"loaders":["fabric"],
            "files":[{"filename":"renderer.jar","primary":true,"size":7,"hashes":{"sha512":ExpectedDigest::Sha512(Sha512::digest(payload).into()).hex()},"url":"https://example.invalid/renderer.jar"}],
            "dependencies":[],"date_published":"2026-01-01T00:00:00Z","status":"listed","version_type":"release"
        });
        server
            .mock("GET", format!("/version/{version}").as_str())
            .with_body(record.to_string())
            .create_async()
            .await;
        listed.push(record);
    }
    server
        .mock("GET", "/project/Root0001/version")
        .match_query(mockito::Matcher::Any)
        .with_body(json!(listed).to_string())
        .create_async()
        .await;
    for (policy, selected_version) in [BatchPolicy::AllRequested, BatchPolicy::ContinueIndependent]
        .into_iter()
        .flat_map(|policy| ["RootVer1", "RootVer2"].map(|version| (policy, version)))
    {
        let root = tempfile::tempdir().unwrap();
        fixture(root.path()).await;
        add_with_catalog(
            &session(root.path(), false),
            options("renderer"),
            ProviderCatalog::for_loopback_tests(&server.url(), None),
        )
        .await
        .unwrap();
        let current = project(root.path());
        let previous_key = current.intent().roots.keys().next().unwrap().clone();
        let key = if policy == BatchPolicy::AllRequested && selected_version == "RootVer1" {
            DependencyKey::parse("renderer=client").unwrap()
        } else {
            previous_key.clone()
        };
        // Exact selection replaces this root's automatic preference, including when
        // the chosen version is already installed. Other author fields must survive.
        let mut intent = current.intent().clone();
        let author = intent.roots.remove(&previous_key).unwrap();
        intent.roots.insert(key.clone(), author);
        let author = intent.roots.get_mut(&key).unwrap();
        author.selection = DependencySelection::Automatic;
        author.releases = Some(ReleasePolicy::Any);
        let source = DocumentCodec
            .decode_intent(&DocumentCodec.encode_intent(&intent).unwrap(), "author")
            .unwrap();
        let mut lock = current.lock().clone();
        let dependency = lock.dependencies.remove(&previous_key).unwrap();
        lock.dependencies.insert(key.clone(), dependency);
        let coverage = lock.coverage.remove(&previous_key).unwrap();
        lock.coverage.insert(key.clone(), coverage);
        assert!(lock.required_edges.is_empty(), "isolated root fixture");
        lock.intent_revision = source.semantic_revision();
        let current = ResolvedProject::validate(intent, lock, source.semantic_revision()).unwrap();
        fs::write(root.path().join("project/empack.yml"), source.original()).unwrap();
        fs::write(
            root.path().join("project/empack.lock"),
            DocumentCodec.encode_lock(&current).unwrap(),
        )
        .unwrap();
        let selected_keys = vec![key.as_str().to_owned()];
        let services = || {
            let catalog = ProviderCatalog::for_loopback_tests(&server.url(), None);
            dependencies::AdditionServices {
                transport: catalog.configure_acquisition(HttpAcquisition::new().unwrap()),
                catalog,
                files: DirectFileLimits::default(),
            }
        };
        let before = crate::test_support::file_bytes(root.path());
        for pins in [
            vec![
                format!("{}=RootVer2", key.as_str()),
                format!("{}=RootVer1", key.as_str()),
            ],
            vec!["missing=RootVer2".into()],
            vec![format!("{}=not a version", key.as_str())],
        ] {
            let error = update::update_with_services(
                &session(root.path(), false),
                crate::application::cli::UpdateArgs {
                    dependencies: selected_keys.clone(),
                    apply: true,
                    continue_independent: matches!(policy, BatchPolicy::ContinueIndependent),
                    pins,
                    ..Default::default()
                },
                services(),
            )
            .await
            .unwrap_err();
            assert_eq!(
                crate::application::exit::classify_error(&error),
                crate::application::exit::EmpackExitCode::Usage
            );
            assert_eq!(crate::test_support::file_bytes(root.path()), before);
        }
        let pins = vec![format!("{}={selected_version}", key.as_str())];
        update::update_with_services(
            &session(root.path(), true),
            crate::application::cli::UpdateArgs {
                dependencies: selected_keys.clone(),
                apply: false,
                continue_independent: matches!(policy, BatchPolicy::ContinueIndependent),
                pins: pins.clone(),
                ..Default::default()
            },
            services(),
        )
        .await
        .unwrap();
        assert_eq!(crate::test_support::file_bytes(root.path()), before);
        let (applying, messages) = session(root.path(), false).record_status_messages();
        update::update_with_services(
            &applying,
            crate::application::cli::UpdateArgs {
                dependencies: selected_keys,
                apply: true,
                continue_independent: matches!(policy, BatchPolicy::ContinueIndependent),
                pins,
                ..Default::default()
            },
            services(),
        )
        .await
        .unwrap();
        let after = project(root.path());
        let selected =
            PinSelector::ModrinthVersion(ModrinthVersionId::parse(selected_version).unwrap());
        let mut expected = current.intent().clone();
        expected.roots.get_mut(&key).unwrap().selection =
            DependencySelection::ProviderPin(selected.clone());
        expected.roots.get_mut(&key).unwrap().releases = None;
        assert_eq!(after.intent(), &expected);
        let messages = messages.lock().unwrap();
        assert!(
            messages
                .iter()
                .any(|text| text.contains("Updated 1 pin; other author settings were kept.")),
            "{messages:?}"
        );
        let changed = usize::from(selected_version == "RootVer2");
        assert!(
            messages
                .iter()
                .any(|text| text
                    .contains(&format!("Changed  {changed}\n    Kept     {}", 1 - changed))),
            "{messages:?}"
        );
        assert_eq!(
            after.lock().dependencies[&key]
                .selected
                .as_ref()
                .unwrap()
                .selection,
            selected
        );
    }
}

fn search_session(
    root: &Path,
    interactive: crate::application::session_mocks::MockInteractiveProvider,
) -> MockCommandSession {
    session(root, false)
        .with_config(MockConfigProvider::new(AppConfig {
            workdir: Some("project".into()),
            state_dir: Some("state".into()),
            cache_dir: Some("cache".into()),
            yes: false,
            curseforge_api_client_key: None,
            ..Default::default()
        }))
        .with_interactive(interactive)
}

#[tokio::test]
async fn interactive_search_preserves_selected_identity_without_publishing() {
    use crate::application::session_mocks::MockInteractiveProvider;
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let interactive = MockInteractiveProvider::new().with_fuzzy_select(1);
    let prompts = interactive.fuzzy_select_calls.clone();
    let selected_session = search_session(root.path(), interactive);
    let mut server = mockito::Server::new_async().await;
    let hit = |id: &str| json!({"project_id":id,"slug":id,"title":id,"project_type":"mod","all_project_types":["mod"],"categories":["fabric"],"versions":["1.21.1"]});
    let request = server
        .mock("GET", "/search")
        .match_query(mockito::Matcher::Any)
        .with_body(
            json!({"hits":[hit("Wrong001"),hit("Right001")],"offset":0,"limit":20,"total_hits":2})
                .to_string(),
        )
        .expect(1)
        .create_async()
        .await;
    let resolution = server.mock("GET", "/project/Right001")
        .with_body(json!({"id":"Right001","slug":"chosen","title":"Chosen","project_type":"mod","loaders":["fabric"]}).to_string())
        .expect(1).create_async().await;
    let before = crate::test_support::file_bytes(root.path());
    let catalog = ProviderCatalog::for_loopback_tests(&server.url(), None);
    let selector = search(
        &selected_session,
        &catalog,
        &project(root.path()),
        "renderer",
        Some(ContentKind::Mod),
        None,
    )
    .await
    .unwrap();
    let resolved = initialize::discover(&selected_session, move |mut scope| async move {
        catalog
            .resolve_selector(&mut scope, selector.0, Default::default())
            .await
    })
    .await
    .unwrap();
    assert_eq!(resolved.id.to_string(), "Right001");
    assert_eq!(*prompts.lock().unwrap(), vec!["Choose a mod for renderer"]);
    request.assert_async().await;
    resolution.assert_async().await;
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
}

#[tokio::test]
async fn identified_cli_file_preserves_supplied_bytes_and_rejects_unverified_batches() {
    use std::io::Write;
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    archive
        .start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    archive
        .write_all(br#"{"schemaVersion":1,"id":"renderer","version":"1"}"#)
        .unwrap();
    let bytes = archive.finish().unwrap().into_inner();
    for outcome in ["exact", "unknown", "mismatch", "changed-resolution"] {
        let root = tempfile::tempdir().unwrap();
        fixture(root.path()).await;
        fs::write(root.path().join("renamed.jar"), &bytes).unwrap();
        let mut server = mockito::Server::new_async().await;
        let mut version = json!({
            "id":"RootVer1","project_id":"Root0001","game_versions":["1.21.1"],"loaders":["fabric"],
            "files":[{"filename":"renderer.jar","primary":true,"size":bytes.len(),"hashes":{
                "sha1":empack_core::digest::ExpectedDigest::Sha1(sha1::Sha1::digest(&bytes).into()).hex(),
                "sha512":empack_core::digest::ExpectedDigest::Sha512(Sha512::digest(&bytes).into()).hex()},
                "url":"https://example.invalid/must-not-download.jar"}],"dependencies":[],
            "date_published":"2026-01-01T00:00:00Z","status":"listed","version_type":"release"
        });
        if outcome == "mismatch" {
            version["files"][0]["hashes"]["sha512"] = json!("00".repeat(64));
        }
        server
            .mock("GET", mockito::Matcher::Regex("^/version_file/.*".into()))
            .with_status(if outcome == "unknown" { 404 } else { 200 })
            .with_body(version.to_string())
            .create_async()
            .await;
        if outcome == "changed-resolution" {
            version["files"][0]["hashes"]["sha512"] = json!("00".repeat(64));
        }
        server
            .mock("GET", "/version/RootVer1")
            .with_body(version.to_string())
            .create_async()
            .await;
        server.mock("GET", "/project/Root0001")
            .with_body(json!({"id":"Root0001","slug":"renderer","title":"Renderer","project_type":"mod","loaders":["fabric"]}).to_string())
            .create_async().await;
        let selected = || AddOptions {
            inputs: vec!["renamed.jar".into()],
            platform: Some(SearchPlatform::Modrinth),
            kind: None,
            version_id: None,
            file_id: None,
            file_plan: None,
            download_as_local: false,
            continue_independent: false,
        };
        let before = crate::test_support::file_bytes(root.path());
        let result = add_with_catalog(
            &session(root.path(), true),
            selected(),
            ProviderCatalog::for_loopback_tests(&server.url(), None),
        )
        .await;
        assert_eq!(result.is_ok(), outcome == "exact", "{outcome}: {result:?}");
        assert_eq!(crate::test_support::file_bytes(root.path()), before);
        let result = add_with_catalog(
            &session(root.path(), false),
            selected(),
            ProviderCatalog::for_loopback_tests(&server.url(), None),
        )
        .await;
        if outcome != "exact" {
            assert!(result.is_err());
            assert_eq!(crate::test_support::file_bytes(root.path()), before);
            continue;
        }
        result.unwrap();
        assert_eq!(
            fs::read(root.path().join("project/pack/mods/renderer.jar")).unwrap(),
            bytes
        );
        let resolved = project(root.path());
        assert!(matches!(
            resolved.intent().roots.values().next().unwrap().source,
            empack_core::model::SourceIntent::Provider(_)
        ));
        assert!(matches!(
            resolved.intent().roots.values().next().unwrap().selection,
            empack_core::model::DependencySelection::ProviderPin(_)
        ));
        let before = crate::test_support::file_bytes(&root.path().join("project"));
        for _ in 0..2 {
            synchronize(&session(root.path(), false), false)
                .await
                .unwrap();
        }
        assert_eq!(
            crate::test_support::file_bytes(&root.path().join("project")),
            before
        );
    }
}

#[tokio::test]
async fn provider_adoption_identifies_bytes_without_reading_foreign_metadata() {
    use empack_core::{digest::ExpectedDigest, model::*};
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let mut server = mockito::Server::new_async().await;
    for id in ["renderer", "Root0001"] {
        server.mock("GET", format!("/project/{id}").as_str())
            .with_body(json!({"id":"Root0001","slug":"renderer","title":"Renderer","project_type":"mod","loaders":["fabric"]}).to_string())
            .create_async().await;
    }
    for (pin, bytes) in [("RootVer1", b"payload"), ("RootVer2", b"updated")] {
        let hash = ExpectedDigest::Sha512(Sha512::digest(bytes).into()).hex();
        let version = json!({
            "id":pin,"project_id":"Root0001","game_versions":["1.21.1"],"loaders":["fabric"],
            "files":[{"filename":"renderer.jar","primary":true,"size":7,"hashes":{"sha512":hash},"url":"https://example.invalid/renderer.jar"}],
            "dependencies":[],"date_published":"2026-01-01T00:00:00Z","status":"listed","version_type":"release"
        });
        server
            .mock("GET", format!("/version/{pin}").as_str())
            .with_body(version.to_string())
            .create_async()
            .await;
        server
            .mock("GET", format!("/version_file/{hash}").as_str())
            .match_query(mockito::Matcher::Any)
            .with_body(version.to_string())
            .create_async()
            .await;
    }
    let latest = server
        .mock("GET", "/project/Root0001/version")
        .match_query(mockito::Matcher::Any)
        .expect(0)
        .create_async()
        .await;
    add_with_catalog(
        &session(root.path(), false),
        options("renderer"),
        ProviderCatalog::for_loopback_tests(&server.url(), None),
    )
    .await
    .unwrap();
    let recorded = project(root.path());
    let key = recorded.intent().roots.keys().next().unwrap().clone();
    let mut intent = recorded.intent().clone();
    intent.roots.get_mut(&key).unwrap().selection = DependencySelection::Automatic;
    intent.roots.get_mut(&key).unwrap().placement = PlacementIntent::Explicit(
        recorded.lock().dependencies[&key].files.as_slice()[0]
            .placements
            .clone(),
    );
    crate::testing::write_authoring(&root.path().join("project/empack.yml"), &intent).unwrap();
    synchronize(&session(root.path(), false), false)
        .await
        .unwrap();
    // Simulate an externally materialized exact version. Foreign metadata is unrelated data.
    fs::create_dir_all(root.path().join("project/pack/mods")).unwrap();
    let metadata = root.path().join("project/pack/mods/renderer.pw.toml");
    let wire = format!(
        "name='Renderer'\nfilename='renderer.jar'\nside='both'\n[download]\nurl='https://example.invalid/renderer.jar'\nhash-format='sha512'\nhash='{}'\n[update.modrinth]\nmod-id='Root0001'\nversion='RootVer2'\n",
        ExpectedDigest::Sha512(Sha512::digest(b"updated").into()).hex()
    );
    fs::write(&metadata, wire).unwrap();
    let installed = root.path().join("project/pack/mods/renderer.jar");
    fs::write(&installed, b"corrupt").unwrap();
    let services = || dependencies::AdditionServices {
        catalog: ProviderCatalog::for_loopback_tests(&server.url(), None),
        transport: HttpAcquisition::for_loopback_tests(),
        files: DirectFileLimits::default(),
    };
    let before = crate::test_support::file_bytes(root.path());
    assert!(
        update::adopt_with_services(
            &session(root.path(), false),
            vec![key.as_str().into()],
            services()
        )
        .await
        .is_err()
    );
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
    fs::write(&installed, b"updated").unwrap();
    // A selected installation cannot override an authored exact pin.
    let intent_path = root.path().join("project/empack.yml");
    let lock_path = root.path().join("project/empack.lock");
    let intent_bytes = fs::read(&intent_path).unwrap();
    let lock_bytes = fs::read(&lock_path).unwrap();
    crate::testing::write_authoring(&intent_path, recorded.intent()).unwrap();
    fs::write(&lock_path, DocumentCodec.encode_lock(&recorded).unwrap()).unwrap();
    let pinned = crate::test_support::file_bytes(root.path());
    assert!(
        update::adopt_with_services(
            &session(root.path(), false),
            vec![key.as_str().into()],
            services()
        )
        .await
        .is_err()
    );
    assert_eq!(crate::test_support::file_bytes(root.path()), pinned);
    crate::testing::write_authoring(&intent_path, &intent).unwrap();
    fs::write(&intent_path, intent_bytes).unwrap();
    fs::write(&lock_path, lock_bytes).unwrap();
    fs::write(&metadata, b"invalid foreign metadata [").unwrap();
    let before = crate::test_support::file_bytes(root.path());
    update::adopt_with_services(
        &session(root.path(), true),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
    update::adopt_with_services(
        &session(root.path(), false),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    assert_eq!(fs::read(&installed).unwrap(), b"updated");
    assert_eq!(
        fs::read(&metadata).unwrap(),
        before[metadata.strip_prefix(root.path()).unwrap()]
    );
    let adopted = project(root.path());
    assert_eq!(adopted.intent(), &intent);
    assert_eq!(
        adopted.lock().dependencies[&key]
            .selected
            .as_ref()
            .unwrap()
            .selection,
        PinSelector::ModrinthVersion(ModrinthVersionId::parse("RootVer2").unwrap())
    );
    let before = crate::test_support::file_bytes(&root.path().join("project"));
    for _ in 0..2 {
        synchronize(&session(root.path(), false), false)
            .await
            .unwrap();
    }
    assert_eq!(
        crate::test_support::file_bytes(&root.path().join("project")),
        before
    );
    // The same observed selection establishes a missing first lock; no latest query is allowed.
    fs::remove_file(root.path().join("project/empack.lock")).unwrap();
    let missing = crate::test_support::file_bytes(root.path());
    update::adopt_with_services(
        &session(root.path(), true),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    assert_eq!(crate::test_support::file_bytes(root.path()), missing);
    update::adopt_with_services(
        &session(root.path(), false),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    assert_eq!(project(root.path()).intent(), &intent);
    assert_eq!(
        project(root.path()).lock().dependencies[&key].selected,
        adopted.lock().dependencies[&key].selected
    );
    let restored = crate::test_support::file_bytes(&root.path().join("project"));
    for _ in 0..2 {
        synchronize(&session(root.path(), false), false)
            .await
            .unwrap();
    }
    assert_eq!(
        crate::test_support::file_bytes(&root.path().join("project")),
        restored
    );
    latest.assert_async().await;
}

#[tokio::test]
async fn supplied_provider_zip_discovers_kind_before_requesting_a_type_choice() {
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    archive
        .start_file("pack.mcmeta", zip::write::SimpleFileOptions::default())
        .unwrap();
    archive
        .write_all(br#"{"pack":{"pack_format":34,"description":"assets"}}"#)
        .unwrap();
    let bytes = archive.finish().unwrap().into_inner();
    fs::write(root.path().join("renamed.zip"), &bytes).unwrap();
    let mut server = mockito::Server::new_async().await;
    let version = json!({
        "id":"AssetVer","project_id":"Assets01","game_versions":["1.21.1"],"loaders":["minecraft"],
        "files":[{"filename":"assets.zip","primary":true,"size":bytes.len(),"hashes":{"sha512":empack_core::digest::ExpectedDigest::Sha512(Sha512::digest(&bytes).into()).hex()},"url":"https://example.invalid/assets.zip"}],
        "dependencies":[],"date_published":"2026-01-01T00:00:00Z","status":"listed","version_type":"release"
    });
    server
        .mock("GET", mockito::Matcher::Regex("^/version_file/.*".into()))
        .with_body(version.to_string())
        .create_async()
        .await;
    server
        .mock("GET", "/version/AssetVer")
        .with_body(version.to_string())
        .create_async()
        .await;
    server.mock("GET", "/project/Assets01").with_body(json!({"id":"Assets01","slug":"assets","title":"Assets","project_type":"resourcepack","loaders":["minecraft"]}).to_string()).create_async().await;
    let selected = || AddOptions {
        inputs: vec!["renamed.zip".into()],
        platform: Some(SearchPlatform::Modrinth),
        kind: None,
        version_id: None,
        file_id: None,
        file_plan: None,
        download_as_local: false,
        continue_independent: false,
    };
    let before = crate::test_support::file_bytes(root.path());
    add_with_catalog(
        &session(root.path(), true),
        selected(),
        ProviderCatalog::for_loopback_tests(&server.url(), None),
    )
    .await
    .unwrap();
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
    add_with_catalog(
        &session(root.path(), false),
        selected(),
        ProviderCatalog::for_loopback_tests(&server.url(), None),
    )
    .await
    .unwrap();
    let resolved = project(root.path());
    let root_entry = resolved.intent().roots.values().next().unwrap();
    assert_eq!(root_entry.kind, ContentKind::ResourcePack);
    assert_eq!(root_entry.requirements.server, Requirement::Unsupported);
    assert_eq!(
        fs::read(root.path().join("project/pack/resourcepacks/assets.zip")).unwrap(),
        bytes
    );
    let before = crate::test_support::file_bytes(&root.path().join("project"));
    for _ in 0..2 {
        synchronize(&session(root.path(), false), false)
            .await
            .unwrap();
    }
    assert_eq!(
        crate::test_support::file_bytes(&root.path().join("project")),
        before
    );
    let mut wrong = selected();
    wrong.kind = Some(CliProjectType::Mod);
    assert!(
        add_with_catalog(
            &session(root.path(), false),
            wrong,
            ProviderCatalog::for_loopback_tests(&server.url(), None)
        )
        .await
        .is_err()
    );
    assert_eq!(
        crate::test_support::file_bytes(&root.path().join("project")),
        before
    );
}

#[tokio::test]
async fn file_plans_reject_unbounded_unsafe_and_unrecognized_selections() {
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let path = root.path().join("files.yml");
    for bytes in [
        b"schema: 1\nfiles: {}\nenvironment: {client: required, server: unsupported}\ntypo: true"
            .to_vec(),
        vec![b'x'; (1 << 20) + 1],
    ] {
        fs::write(&path, bytes).unwrap();
        let before = crate::test_support::file_bytes(root.path());
        assert!(
            file_plan::read(&session(root.path(), false), path.clone())
                .await
                .is_err()
        );
        assert_eq!(crate::test_support::file_bytes(root.path()), before);
    }
    #[cfg(unix)]
    {
        let linked = root.path().join("linked.yml");
        std::os::unix::fs::symlink(&path, &linked).unwrap();
        assert!(
            file_plan::read(&session(root.path(), false), linked)
                .await
                .is_err()
        );
    }
    let mut selected = options("renderer");
    selected.file_plan = Some("files.yml".into());
    selected.inputs.push("other".into());
    assert!(selected.pin().is_err());
}

#[tokio::test]
async fn world_archive_members_remain_one_identity_across_commands() {
    use empack_core::{
        model::{ContentKind, SourceIntent},
        path::{PathSyntax, PortableRelPath},
    };
    use std::io::{Read, Write};
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let mut intent = project(root.path()).intent().clone();
    intent.layout.insert(
        ContentKind::World,
        PortableRelPath::parse("saves", PathSyntax::ProjectContent).unwrap(),
    );
    crate::testing::write_authoring(&root.path().join("project/empack.yml"), &intent).unwrap();
    synchronize(&session(root.path(), false), false)
        .await
        .unwrap();
    let write_archive = |members: &[(&str, &[u8])]| {
        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in members {
            archive
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(bytes).unwrap();
        }
        fs::write(
            root.path().join("adventure.zip"),
            archive.finish().unwrap().into_inner(),
        )
        .unwrap();
    };
    let selected = || AddOptions {
        inputs: vec!["adventure.zip".into()],
        platform: None,
        kind: Some(CliProjectType::World),
        version_id: None,
        file_id: None,
        file_plan: None,
        download_as_local: false,
        continue_independent: false,
    };
    for bad in [
        vec![
            ("Wrapped/level.dat", b"world".as_slice()),
            ("outside.txt", b"outside".as_slice()),
        ],
        vec![
            ("first/level.dat", b"a".as_slice()),
            ("second/level.dat", b"b".as_slice()),
        ],
        vec![("level.dat", b"".as_slice())],
    ] {
        write_archive(&bad);
        let before = crate::test_support::file_bytes(root.path());
        assert!(add(&session(root.path(), false), selected()).await.is_err());
        assert_eq!(crate::test_support::file_bytes(root.path()), before);
    }
    write_archive(&[
        ("Wrapped/level.dat", b"world"),
        ("Wrapped/region/r.0.0.mca", b"region"),
    ]);
    let before = crate::test_support::file_bytes(root.path());
    add(&session(root.path(), true), selected()).await.unwrap();
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
    add(&session(root.path(), false), selected()).await.unwrap();
    let resolved = project(root.path());
    assert_eq!(resolved.intent().roots.len(), 1);
    assert!(
        matches!(&resolved.intent().roots.values().next().unwrap().source,SourceIntent::LocalFiles(members) if members.len()==2)
    );
    let world = root.path().join("project/pack/saves/adventure");
    assert_eq!(fs::read(world.join("region/r.0.0.mca")).unwrap(), b"region");
    assert_eq!(
        resolved
            .lock()
            .dependencies
            .values()
            .next()
            .unwrap()
            .files
            .as_slice()
            .len(),
        2
    );
    for _ in 0..2 {
        let before = crate::test_support::file_bytes(&root.path().join("project"));
        synchronize(&session(root.path(), false), false)
            .await
            .unwrap();
        assert_eq!(
            crate::test_support::file_bytes(&root.path().join("project")),
            before
        );
    }
    build(
        &session(root.path(), false),
        &crate::application::BuildArgs {
            targets: vec!["prism".into()],
            delivery: Some("bundled".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let artifact = fs::read_dir(root.path().join("project/dist"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "zip"))
        .unwrap();
    let mut archive = zip::ZipArchive::new(fs::File::open(artifact).unwrap()).unwrap();
    let mut bytes = vec![];
    archive
        .by_name(".minecraft/saves/adventure/region/r.0.0.mca")
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(bytes, b"region");
    fs::write(world.join("region/r.0.0.mca"), b"changed-region").unwrap();
    let before = crate::test_support::file_bytes(root.path());
    assert!(
        synchronize(&session(root.path(), false), false)
            .await
            .is_err()
    );
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
    adopt(&session(root.path(), false), vec!["adventure".into()])
        .await
        .unwrap();
    synchronize(&session(root.path(), false), false)
        .await
        .unwrap();
    // Losing the lock does not authorize claiming existing files as new installations.
    let saved_lock = fs::read(root.path().join("project/empack.lock")).unwrap();
    fs::remove_file(root.path().join("project/empack.lock")).unwrap();
    let missing_lock = crate::test_support::file_bytes(root.path());
    assert!(
        synchronize(&session(root.path(), false), false)
            .await
            .is_err()
    );
    assert_eq!(crate::test_support::file_bytes(root.path()), missing_lock);
    fs::write(root.path().join("project/empack.lock"), saved_lock).unwrap();
    let rebuilt = project(root.path());
    let mut invalid = rebuilt.lock().clone();
    let dependency = invalid.dependencies.values_mut().next().unwrap();
    dependency.files =
        empack_core::model::NonEmpty::new(vec![dependency.files.as_slice()[0].clone()]).unwrap();
    assert!(
        empack_core::model::ResolvedProject::validate(
            rebuilt.intent().clone(),
            invalid,
            rebuilt.lock().intent_revision
        )
        .is_err()
    );
    let mut invalid = rebuilt.lock().clone();
    let dependency = invalid.dependencies.values_mut().next().unwrap();
    let mut members = dependency.files.clone().into_vec();
    members[0].acquisition = empack_core::model::AcquisitionSpec::Local(
        PortableRelPath::parse("pack/unrelated", PathSyntax::ProjectContent).unwrap(),
    );
    dependency.files = empack_core::model::NonEmpty::new(members).unwrap();
    assert!(
        empack_core::model::ResolvedProject::validate(
            rebuilt.intent().clone(),
            invalid,
            rebuilt.lock().intent_revision
        )
        .is_err()
    );
    crate::application::execute_command_with_session(
        crate::application::Commands::Remove {
            mods: vec!["adventure".into()],
            forget: true,
            acknowledge_unknown: false,
        },
        &session(root.path(), false),
    )
    .await
    .unwrap();
    assert!(project(root.path()).intent().roots.is_empty());
    update_command(
        &session(root.path(), false),
        crate::application::cli::UpdateArgs {
            dependencies: vec!["adventure".into()],
            apply: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    fs::write(world.join("region/r.0.0.mca"), b"demoted edit").unwrap();
    adopt(&session(root.path(), false), vec!["adventure".into()])
        .await
        .unwrap();
    assert!(project(root.path()).intent().roots.is_empty());
    let retained = crate::test_support::file_bytes(&root.path().join("project"));
    for _ in 0..2 {
        synchronize(&session(root.path(), false), false)
            .await
            .unwrap();
    }
    assert!(crate::test_support::file_bytes(&root.path().join("project")) == retained);
    fs::write(world.join("untracked.txt"), b"keep me").unwrap();
    crate::application::execute_command_with_session(
        crate::application::Commands::Remove {
            mods: vec!["adventure".into()],
            forget: false,
            acknowledge_unknown: true,
        },
        &session(root.path(), false),
    )
    .await
    .unwrap();
    assert!(!world.join("level.dat").exists());
    assert!(!world.join("region/r.0.0.mca").exists());
    assert_eq!(fs::read(world.join("untracked.txt")).unwrap(), b"keep me");
}

#[tokio::test]
async fn provider_world_requires_destination_before_publication() {
    let mut server = mockito::Server::new_async().await;
    server
        .mock("GET", "/mods/42")
        .with_body(
            json!({"data":{"id":42,"gameId":432,"name":"World","slug":"world","classId":17}})
                .to_string(),
        )
        .create_async()
        .await;
    server.mock("GET","/mods/42/files/456").with_body(json!({"data":{"id":456,"gameId":432,"modId":42,"fileName":"world.zip","fileLength":7,"downloadUrl":null,"hashes":[{"algo":2,"value":"321c3cf486ed509164edec1e1981fec8"}],"gameVersions":["1.21.1"],"dependencies":[],"isAvailable":true,"releaseType":1,"fileDate":"2026-01-01T00:00:00Z"}}).to_string()).create_async().await;
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let mut selected = options("42");
    selected.platform = Some(SearchPlatform::Curseforge);
    selected.version_id = None;
    selected.file_id = Some("456".into());
    let before = crate::test_support::file_bytes(root.path());
    let error = add_with_catalog(
        &session(root.path(), false),
        selected,
        ProviderCatalog::for_loopback_tests(&server.url(), Some("test-key".into())),
    )
    .await
    .unwrap_err();
    assert!(format!("{error:#}").contains("worlds require an explicit destination"));
    assert_eq!(crate::test_support::file_bytes(root.path()), before);
}

#[tokio::test]
async fn multiple_worlds_and_large_member_updates_share_admission_without_splitting_identity() {
    use empack_core::path::{PathSyntax, PortableRelPath};
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let mut intent = project(root.path()).intent().clone();
    intent.layout.insert(
        ContentKind::World,
        PortableRelPath::parse("saves", PathSyntax::ProjectContent).unwrap(),
    );
    crate::testing::write_authoring(&root.path().join("project/empack.yml"), &intent).unwrap();
    synchronize(&session(root.path(), false), false)
        .await
        .unwrap();
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    archive
        .start_file("level.dat", zip::write::SimpleFileOptions::default())
        .unwrap();
    archive.write_all(b"world").unwrap();
    for i in 0..130 {
        archive
            .start_file(
                format!("region/r.{i}.0.mca"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        archive.write_all(b"region").unwrap();
    }
    let bytes = archive.finish().unwrap().into_inner();
    for name in ["first.zip", "second.zip"] {
        fs::write(root.path().join(name), &bytes).unwrap();
    }
    add(
        &session(root.path(), false),
        AddOptions {
            inputs: vec!["first.zip".into(), "second.zip".into()],
            platform: None,
            kind: Some(CliProjectType::World),
            version_id: None,
            file_id: None,
            file_plan: None,
            download_as_local: false,
            continue_independent: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(project(root.path()).lock().dependencies.len(), 2);
    let before = crate::test_support::file_bytes(&root.path().join("project"));
    update_command(
        &session(root.path(), false),
        crate::application::cli::UpdateArgs {
            dependencies: vec!["first".into()],
            apply: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    synchronize(&session(root.path(), false), false)
        .await
        .unwrap();
    assert_eq!(
        crate::test_support::file_bytes(&root.path().join("project")),
        before
    );
    assert!(
        project(root.path())
            .lock()
            .dependencies
            .values()
            .all(|dependency| dependency.files.as_slice().len() == 131)
    );
}

#[tokio::test]
async fn url_adoption_preserves_origins_and_side_placements_without_remote_acquisition() {
    use crate::engine::addition::{
        DirectFileInput, DirectFileSource, FileEvidence, FileKindPolicy,
    };
    use empack_core::{
        model::*,
        path::InstallDestination,
        requirements::{Requirement, Requirements},
    };
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let mut server = mockito::Server::new_async().await;
    let download = server
        .mock("GET", "/original")
        .with_body("original")
        .expect(1)
        .create_async()
        .await;
    let services = || dependencies::AdditionServices {
        catalog: ProviderCatalog::for_loopback_tests(&server.url(), None),
        transport: HttpAcquisition::for_loopback_tests(),
        files: DirectFileLimits::default(),
    };
    let key = DependencyKey::parse("url-config").unwrap();
    let origins = NonEmpty::new(vec!["https://example.invalid/original".into()]).unwrap();
    let requirements = Requirements {
        client: Requirement::Required,
        server: Requirement::Unsupported,
    };
    dependencies::add_with_services(
        &session(root.path(), false),
        NonEmpty::new(vec![AddHostInput::File(DirectFileInput {
            role: crate::engine::addition::FileInputRole::Primary,
            key: key.clone(),
            title: "URL config".into(),
            source: DirectFileSource::Download {
                origins: origins.clone(),
                alternatives: NonEmpty::new(vec![format!("{}/original", server.url())]).unwrap(),
            },
            evidence: FileEvidence::AcceptObserved,
            kind: ContentKind::Config,
            kind_policy: FileKindPolicy::AcceptUnrecognized,
            requirements: requirements.clone(),
            placements: NonEmpty::new(vec![Placement {
                destination: InstallDestination::parse("config/custom.txt").unwrap(),
                layer: ContentLayer::Client,
                requirements,
            }])
            .unwrap(),
        })])
        .unwrap(),
        ReleasePolicy::PreferStable,
        SourceEvidencePolicy::Compatibility,
        ExistingDependencyPolicy::RejectExisting,
        services(),
    )
    .await
    .unwrap();
    let payload = root
        .path()
        .join("project/overrides/client/config/custom.txt");
    assert_eq!(fs::read(&payload).unwrap(), b"original");
    // Imported URL files use their own stable role; adoption must not rename it to primary.
    let recorded = project(root.path());
    let mut intent = recorded.intent().clone();
    let mut lock = recorded.lock().clone();
    let mut files = lock.dependencies[&key].files.as_slice().to_vec();
    files[0].slot = FileSlot::parse("imported-content").unwrap();
    intent.roots.get_mut(&key).unwrap().placement = PlacementIntent::ByFile(BTreeMap::from([(
        files[0].slot.clone(),
        files[0].placements.clone(),
    )]));
    lock.dependencies.get_mut(&key).unwrap().files = NonEmpty::new(files).unwrap();
    let wire = DocumentCodec.encode_intent(&intent).unwrap();
    let source = DocumentCodec.decode_intent(&wire, "imported role").unwrap();
    lock.intent_revision = source.semantic_revision();
    let recorded = ResolvedProject::validate(intent, lock, source.semantic_revision()).unwrap();
    crate::testing::write_authoring(&root.path().join("project/empack.yml"), recorded.intent())
        .unwrap();
    fs::write(
        root.path().join("project/empack.lock"),
        DocumentCodec.encode_lock(&recorded).unwrap(),
    )
    .unwrap();
    let before = project(root.path());
    fs::write(&payload, b"changed locally").unwrap();
    let changed = crate::test_support::file_bytes(root.path());
    update::adopt_with_services(
        &session(root.path(), true),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    assert_eq!(crate::test_support::file_bytes(root.path()), changed);
    update::adopt_with_services(
        &session(root.path(), false),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    let after = project(root.path());
    assert_eq!(after.intent(), before.intent());
    let dependency = &after.lock().dependencies[&key];
    assert_eq!(dependency.identity, ResolvedIdentity::Url(key.clone()));
    assert_eq!(
        dependency.files.as_slice()[0].slot.as_str(),
        "imported-content"
    );
    assert_eq!(
        dependency.files.as_slice()[0].acquisition,
        AcquisitionSpec::Url(origins)
    );
    assert_eq!(
        dependency.files.as_slice()[0].placements,
        before.lock().dependencies[&key].files.as_slice()[0].placements
    );
    assert_ne!(
        dependency.files.as_slice()[0].expected,
        before.lock().dependencies[&key].files.as_slice()[0].expected
    );
    assert_eq!(fs::read(&payload).unwrap(), b"changed locally");
    let adopted = crate::test_support::file_bytes(&root.path().join("project"));
    for _ in 0..2 {
        synchronize(&session(root.path(), false), false)
            .await
            .unwrap();
    }
    assert_eq!(
        crate::test_support::file_bytes(&root.path().join("project")),
        adopted
    );
    // Explicit source pins still bind adoption; accepting local drift cannot silently relax them.
    let mut intent = after.intent().clone();
    let mut lock = after.lock().clone();
    let digest = empack_core::digest::ExpectedDigest::Sha256(
        *dependency.files.as_slice()[0]
            .expected
            .accepted_observation
            .as_ref()
            .unwrap()
            .bytes(),
    );
    let digests = empack_core::digest::DigestSet::new(vec![digest]).unwrap();
    intent.roots.get_mut(&key).unwrap().selection =
        DependencySelection::ContentAssertions(digests.clone());
    let mut files = lock.dependencies[&key].files.as_slice().to_vec();
    files[0].expected.digests = Some(digests);
    lock.dependencies.get_mut(&key).unwrap().files = NonEmpty::new(files).unwrap();
    let wire = DocumentCodec.encode_intent(&intent).unwrap();
    let decoded = DocumentCodec
        .decode_intent(&wire, "pinned fixture")
        .unwrap();
    lock.intent_revision = decoded.semantic_revision();
    let pinned = ResolvedProject::validate(intent, lock, decoded.semantic_revision()).unwrap();
    crate::testing::write_authoring(&root.path().join("project/empack.yml"), pinned.intent())
        .unwrap();
    fs::write(
        root.path().join("project/empack.lock"),
        DocumentCodec.encode_lock(&pinned).unwrap(),
    )
    .unwrap();
    fs::write(&payload, b"conflicts with authored pin").unwrap();
    let before_failure = crate::test_support::file_bytes(root.path());
    assert!(
        update::adopt_with_services(
            &session(root.path(), false),
            vec![key.as_str().into()],
            services()
        )
        .await
        .is_err()
    );
    assert!(crate::test_support::file_bytes(root.path()) == before_failure);
    #[cfg(unix)]
    {
        let outside = root.path().join("outside");
        fs::write(&outside, b"outside sentinel").unwrap();
        fs::remove_file(&payload).unwrap();
        std::os::unix::fs::symlink(&outside, &payload).unwrap();
        assert!(
            update::adopt_with_services(
                &session(root.path(), false),
                vec![key.as_str().into()],
                services()
            )
            .await
            .is_err()
        );
        assert_eq!(fs::read(&outside).unwrap(), b"outside sentinel");
        assert!(
            fs::symlink_metadata(&payload)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }
    download.assert_async().await;
}

#[tokio::test]
async fn provider_side_adoption_identifies_exact_bytes_and_keeps_every_placement() {
    use empack_core::{digest::ExpectedDigest, model::*};
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    let mut server = mockito::Server::new_async().await;
    for id in ["renderer", "Root0001", "Other001"] {
        let canonical = if id == "Other001" {
            "Other001"
        } else {
            "Root0001"
        };
        server.mock("GET", format!("/project/{id}").as_str())
            .with_body(json!({"id":canonical,"slug":"renderer","title":"Renderer","project_type":"mod","loaders":["fabric"]}).to_string()).create_async().await;
    }
    for (pin, bytes, owner) in [
        ("RootVer1", "original", "Root0001"),
        ("RootVer2", "changed", "Root0001"),
        ("OtherVer", "unrelated", "Other001"),
    ] {
        let hash = ExpectedDigest::Sha512(Sha512::digest(bytes.as_bytes()).into()).hex();
        let version = json!({"id":pin,"project_id":owner,"game_versions":["1.21.1"],"loaders":["fabric"],
            "files":[{"filename":"renderer.jar","primary":true,"size":bytes.len(),"hashes":{"sha512":hash},"url":"https://example.invalid/renderer.jar"}],
            "dependencies":[],"date_published":"2026-01-01T00:00:00Z","status":"listed","version_type":"release"});
        server
            .mock("GET", format!("/version/{pin}").as_str())
            .with_body(version.to_string())
            .create_async()
            .await;
        server
            .mock("GET", format!("/version_file/{hash}").as_str())
            .match_query(mockito::Matcher::Any)
            .with_body(version.to_string())
            .create_async()
            .await;
    }
    let latest = server
        .mock("GET", "/project/Root0001/version")
        .match_query(mockito::Matcher::Any)
        .expect(0)
        .create_async()
        .await;
    let environment = json!({"client":"required","server":"unsupported"});
    fs::write(
        root.path().join("files.yml"),
        json!({"schema":1,"environment":environment,"files":{"renderer.jar":[
            {"destination":"mods/selected.jar","layer":"client","environment":environment},
            {"destination":"mods/copied.jar","layer":"client","environment":environment}
        ]}})
        .to_string(),
    )
    .unwrap();
    let mut selected = options("renderer");
    selected.file_plan = Some("files.yml".into());
    add_with_catalog(
        &session(root.path(), false),
        selected,
        ProviderCatalog::for_loopback_tests(&server.url(), None),
    )
    .await
    .unwrap();
    let recorded = project(root.path());
    let key = recorded.intent().roots.keys().next().unwrap().clone();
    let mut intent = recorded.intent().clone();
    intent.roots.get_mut(&key).unwrap().selection = DependencySelection::Automatic;
    crate::testing::write_authoring(&root.path().join("project/empack.yml"), &intent).unwrap();
    synchronize(&session(root.path(), false), false)
        .await
        .unwrap();
    let dir = root.path().join("project/overrides/client/mods");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("selected.jar"), b"changed").unwrap();
    fs::write(dir.join("copied.jar"), b"changed").unwrap();
    let services = || dependencies::AdditionServices {
        catalog: ProviderCatalog::for_loopback_tests(&server.url(), None),
        transport: HttpAcquisition::for_loopback_tests(),
        files: DirectFileLimits::default(),
    };
    let before = crate::test_support::file_bytes(root.path());
    update::adopt_with_services(
        &session(root.path(), true),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    assert!(crate::test_support::file_bytes(root.path()) == before);
    for (first, second) in [("unrelated", "unrelated"), ("changed", "original")] {
        fs::write(dir.join("selected.jar"), first).unwrap();
        fs::write(dir.join("copied.jar"), second).unwrap();
        let bad = crate::test_support::file_bytes(root.path());
        assert!(
            update::adopt_with_services(
                &session(root.path(), false),
                vec![key.as_str().into()],
                services()
            )
            .await
            .is_err()
        );
        assert!(crate::test_support::file_bytes(root.path()) == bad);
    }
    fs::write(dir.join("selected.jar"), b"changed").unwrap();
    fs::write(dir.join("copied.jar"), b"changed").unwrap();
    update::adopt_with_services(
        &session(root.path(), false),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    let adopted = project(root.path());
    assert_eq!(adopted.intent(), &intent);
    assert_eq!(
        adopted.lock().dependencies[&key]
            .selected
            .as_ref()
            .unwrap()
            .selection,
        PinSelector::ModrinthVersion(ModrinthVersionId::parse("RootVer2").unwrap())
    );
    let after = crate::test_support::file_bytes(&root.path().join("project"));
    for _ in 0..2 {
        synchronize(&session(root.path(), false), false)
            .await
            .unwrap();
    }
    assert!(crate::test_support::file_bytes(&root.path().join("project")) == after);
    // The same observed selection establishes a missing first lock; no latest query is allowed.
    fs::remove_file(root.path().join("project/empack.lock")).unwrap();
    let missing = crate::test_support::file_bytes(root.path());
    update::adopt_with_services(
        &session(root.path(), true),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    assert_eq!(crate::test_support::file_bytes(root.path()), missing);
    update::adopt_with_services(
        &session(root.path(), false),
        vec![key.as_str().into()],
        services(),
    )
    .await
    .unwrap();
    assert_eq!(project(root.path()).intent(), adopted.intent());
    assert_eq!(
        project(root.path()).lock().dependencies[&key].selected,
        adopted.lock().dependencies[&key].selected
    );
    let restored = crate::test_support::file_bytes(&root.path().join("project"));
    for _ in 0..2 {
        synchronize(&session(root.path(), false), false)
            .await
            .unwrap();
    }
    assert_eq!(
        crate::test_support::file_bytes(&root.path().join("project")),
        restored
    );
    latest.assert_async().await;
}

fn adoption_jar(id: &str) -> Vec<u8> {
    use std::io::Write;
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    archive
        .start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    archive
        .write_all(
            json!({"schemaVersion":1,"id":id,"version":"1"})
                .to_string()
                .as_bytes(),
        )
        .unwrap();
    archive.finish().unwrap().into_inner()
}

#[tokio::test]
async fn new_adoption_inputs_verify_installed_bytes_without_adding_or_downloading_payloads() {
    for missing_lock in [false, true] {
        let root = tempfile::tempdir().unwrap();
        fixture(root.path()).await;
        if missing_lock {
            fs::remove_file(root.path().join("project/empack.lock")).unwrap();
        }
        let bytes = adoption_jar("fixture");
        fs::write(root.path().join("fixture.jar"), &bytes).unwrap();
        fs::create_dir_all(root.path().join("project/pack/mods")).unwrap();
        fs::write(root.path().join("project/pack/mods/fixture.jar"), b"wrong").unwrap();
        fs::write(root.path().join("project/pack/mods/remote.jar"), &bytes).unwrap();
        let host = root.path();
        let adopt = |dry| async move {
            let mut selected = options("fixture.jar");
            selected.platform = None;
            selected.version_id = None;
            selected
                .inputs
                .push("https://example.invalid/remote.jar".into());
            selected_with_catalog(
                &session(host, dry),
                selected,
                ProviderCatalog::for_loopback_tests("http://127.0.0.1:9", None),
                InputOperation::Adopt,
            )
            .await
        };
        let before = crate::test_support::file_bytes(root.path());
        assert!(adopt(false).await.is_err());
        assert_eq!(crate::test_support::file_bytes(root.path()), before);
        fs::write(root.path().join("project/pack/mods/fixture.jar"), &bytes).unwrap();
        let before = crate::test_support::file_bytes(root.path());
        adopt(true).await.unwrap();
        assert_eq!(crate::test_support::file_bytes(root.path()), before);
        adopt(false).await.unwrap();
        let current = project(root.path());
        assert_eq!(current.intent().roots.len(), 2);
        assert!(matches!(
            current.intent().roots[&empack_core::model::DependencyKey::parse("remote").unwrap()]
                .source,
            empack_core::model::SourceIntent::Url(_)
        ));
        for name in ["fixture.jar", "remote.jar"] {
            assert_eq!(
                fs::read(root.path().join("project/pack/mods").join(name)).unwrap(),
                bytes
            );
        }
        let adopted = crate::test_support::file_bytes(&root.path().join("project"));
        for _ in 0..2 {
            synchronize(&session(root.path(), false), false)
                .await
                .unwrap();
        }
        assert_eq!(
            crate::test_support::file_bytes(&root.path().join("project")),
            adopted
        );
        let mut latest = options("renderer");
        latest.version_id = None;
        assert!(
            selected_with_catalog(
                &session(root.path(), false),
                latest,
                ProviderCatalog::for_loopback_tests("http://127.0.0.1:9", None),
                InputOperation::Adopt
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("exact --version-id")
        );
        assert_eq!(
            crate::test_support::file_bytes(&root.path().join("project")),
            adopted
        );
    }
}

#[tokio::test]
async fn new_provider_adoption_reuses_explicit_file_plans_and_rejects_incomplete_copies() {
    use empack_core::digest::ExpectedDigest;
    for identify in [false, true] {
        let payload = adoption_jar("renderer");
        let hash = ExpectedDigest::Sha512(Sha512::digest(&payload).into()).hex();
        let root = tempfile::tempdir().unwrap();
        fixture(root.path()).await;
        let mut server = mockito::Server::new_async().await;
        for selector in ["renderer", "Root0001"] {
            server.mock("GET", format!("/project/{selector}").as_str()).with_body(json!({"id":"Root0001","slug":"renderer","title":"Renderer","project_type":"mod","loaders":["fabric"]}).to_string()).create_async().await;
        }
        let version = json!({
            "id":"RootVer1","project_id":"Root0001","game_versions":["1.21.1"],"loaders":["fabric"],
            "files":[{"filename":"renderer.jar","primary":true,"size":payload.len(),"hashes":{"sha512":hash},"url":"https://example.invalid/no-download.jar"}],
            "dependencies":[],"date_published":"2026-01-01T00:00:00Z","status":"listed","version_type":"release"
        });
        server
            .mock("GET", "/version/RootVer1")
            .with_body(version.to_string())
            .create_async()
            .await;
        server
            .mock("GET", format!("/version_file/{hash}").as_str())
            .match_query(mockito::Matcher::Any)
            .with_body(version.to_string())
            .create_async()
            .await;
        fs::write(root.path().join("renderer.jar"), &payload).unwrap();
        let latest = server
            .mock("GET", "/project/Root0001/version")
            .match_query(mockito::Matcher::Any)
            .expect(0)
            .create_async()
            .await;
        let environment = json!({"client":"required","server":"unsupported"});
        fs::write(
            root.path().join("files.yml"),
            json!({"schema":1,"environment":environment,"files":{"renderer.jar":[
                {"destination":"mods/renamed.jar","layer":"client","environment":environment},
                {"destination":"mods/copy.jar","layer":"client","environment":environment}
            ]}})
            .to_string(),
        )
        .unwrap();
        fs::create_dir_all(root.path().join("project/overrides/client/mods")).unwrap();
        fs::write(
            root.path()
                .join("project/overrides/client/mods/renamed.jar"),
            &payload,
        )
        .unwrap();
        let host = root.path();
        let endpoint = server.url();
        let adopt = |dry| {
            let endpoint = endpoint.clone();
            async move {
                let mut selected = options(if identify { "renderer.jar" } else { "renderer" });
                if identify {
                    selected.version_id = None;
                }
                selected.file_plan = Some("files.yml".into());
                selected_with_catalog(
                    &session(host, dry),
                    selected,
                    ProviderCatalog::for_loopback_tests(&endpoint, None),
                    InputOperation::Adopt,
                )
                .await
            }
        };
        let incomplete = crate::test_support::file_bytes(root.path());
        assert!(adopt(false).await.is_err());
        assert_eq!(crate::test_support::file_bytes(root.path()), incomplete);
        fs::write(
            root.path().join("project/overrides/client/mods/copy.jar"),
            &payload,
        )
        .unwrap();
        let before = crate::test_support::file_bytes(root.path());
        adopt(true).await.unwrap();
        assert_eq!(crate::test_support::file_bytes(root.path()), before);
        adopt(false).await.unwrap();
        let resolved = project(root.path());
        let selected = resolved.lock().dependencies.values().next().unwrap();
        assert_eq!(
            selected.selected.as_ref().unwrap().selection,
            PinSelector::ModrinthVersion(ModrinthVersionId::parse("RootVer1").unwrap())
        );
        assert_eq!(selected.files.as_slice()[0].placements.as_slice().len(), 2);
        let committed = crate::test_support::file_bytes(&root.path().join("project"));
        for _ in 0..2 {
            synchronize(&session(root.path(), false), false)
                .await
                .unwrap();
        }
        assert_eq!(
            crate::test_support::file_bytes(&root.path().join("project")),
            committed
        );
        latest.assert_async().await;
    }
}

#[tokio::test]
async fn new_provider_adoption_refuses_unknown_and_ambiguous_byte_identity_without_edits() {
    use empack_core::digest::ExpectedDigest;
    let payload = adoption_jar("renderer");
    let sha512 = ExpectedDigest::Sha512(Sha512::digest(&payload).into()).hex();
    let sha1 = ExpectedDigest::Sha1(sha1::Sha1::digest(&payload).into()).hex();
    let fingerprint_bytes: Vec<_> = payload
        .iter()
        .copied()
        .filter(|byte| !matches!(byte, 9 | 10 | 13 | 32))
        .collect();
    let fingerprint = murmur2::murmur2(&fingerprint_bytes, 1);
    for mode in ["unknown", "identities", "file-roles"] {
        let root = tempfile::tempdir().unwrap();
        fixture(root.path()).await;
        fs::write(root.path().join("renderer.jar"), &payload).unwrap();
        fs::create_dir_all(root.path().join("project/pack/mods")).unwrap();
        fs::write(root.path().join("project/pack/mods/renderer.jar"), &payload).unwrap();
        fs::write(
            root.path().join("project/prior-build.zip"),
            b"Retain prior artifact",
        )
        .unwrap();
        let mut server = mockito::Server::new_async().await;
        let lookup;
        let mut projects = Vec::new();
        let (platform, credential, diagnostic) = if mode == "identities" {
            let matches: Vec<_> = [123, 456]
                .into_iter()
                .map(|id| {
                    json!({"id":id,"file":{
                        "id":id+1,"modId":id,"gameId":432,"fileFingerprint":fingerprint,
                        "fileName":"renderer.jar","fileLength":payload.len(),
                        "hashes":[{"algo":1,"value":sha1}],"downloadUrl":null,
                        "gameVersions":["1.21.1","Fabric"],"dependencies":[]
                    }})
                })
                .collect();
            lookup = server
                .mock("POST", "/fingerprints/432")
                .with_body(json!({"data":{"isCacheBuilt":true,"exactMatches":matches}}).to_string())
                .expect(2)
                .create_async()
                .await;
            for id in [123, 456] {
                projects.push(
                    server
                        .mock("GET", format!("/mods/{id}").as_str())
                        .with_body(
                            json!({"data":{"id":id,"gameId":432,"classId":6,
                        "slug":format!("renderer-{id}"),"name":"Renderer"}})
                            .to_string(),
                        )
                        .expect(2)
                        .create_async()
                        .await,
                );
            }
            (
                SearchPlatform::Curseforge,
                Some("fixture-key".into()),
                "Multiple provider identities match",
            )
        } else {
            let request = server
                .mock("GET", format!("/version_file/{sha512}").as_str())
                .match_query(mockito::Matcher::Any)
                .expect(2);
            lookup = if mode == "unknown" {
                request.with_status(404).create_async().await
            } else {
                let files: Vec<_> = ["renderer.jar","copy.jar"].into_iter().map(|name| json!({
                    "filename":name,"primary":false,"size":payload.len(),"hashes":{"sha512":sha512},
                    "url":format!("https://example.invalid/{name}")
                })).collect();
                projects.push(
                    server
                        .mock("GET", "/project/Root0001")
                        .with_body(
                            json!({"id":"Root0001","slug":"renderer","title":"Renderer",
                        "project_type":"mod","loaders":["fabric"]})
                            .to_string(),
                        )
                        .expect(2)
                        .create_async()
                        .await,
                );
                request
                    .with_body(
                        json!({"id":"RootVer1","project_id":"Root0001",
                    "game_versions":["1.21.1"],"loaders":["fabric"],"files":files,
                    "dependencies":[]})
                        .to_string(),
                    )
                    .create_async()
                    .await
            };
            (
                SearchPlatform::Modrinth,
                None,
                if mode == "unknown" {
                    "No provider identity verified"
                } else {
                    "Provider bytes match multiple file roles"
                },
            )
        };
        let before = crate::test_support::file_bytes(root.path());
        for dry in [true, false] {
            let (host, messages) = session(root.path(), dry).record_status_messages();
            let mut selected = options("renderer.jar");
            selected.platform = Some(platform.clone());
            selected.version_id = None;
            let error = selected_with_catalog(
                &host,
                selected,
                ProviderCatalog::for_loopback_tests(&server.url(), credential.clone()),
                InputOperation::Adopt,
            )
            .await
            .unwrap_err();
            let diagnostic_text = format!("{error:#}");
            assert!(
                diagnostic_text.contains(diagnostic),
                "{mode}: {diagnostic_text}"
            );
            assert_eq!(
                crate::test_support::file_bytes(root.path()),
                before,
                "{mode}, dry={dry}"
            );
            assert!(
                !messages
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|message| message.contains("Adopted "))
            );
        }
        lookup.assert_async().await;
        for project in projects {
            project.assert_async().await;
        }
    }
}

mod provider_world;

#[tokio::test]
async fn primary_placement_update_survives_filename_change_and_converges_with_sync() {
    use empack_core::model::*;
    let mut server = mockito::Server::new_async().await;
    for selector in ["renderer", "Root0001"] {
        server.mock("GET", format!("/project/{selector}").as_str())
            .with_body(json!({"id":"Root0001","slug":"renderer","title":"Renderer","project_type":"mod","loaders":["fabric"]}).to_string())
            .create_async().await;
    }
    let version = |id: &str, filename: &str| {
        json!({
            "id":id,"project_id":"Root0001","game_versions":["1.21.1"],"loaders":["fabric"],
            "files":[{"filename":filename,"primary":true,"size":7,"hashes":{
                "sha512":empack_core::digest::ExpectedDigest::Sha512(Sha512::digest(b"payload").into()).hex()},
                "url":format!("https://example.invalid/{filename}")}],"dependencies":[],
            "date_published":if id=="RootVer2" {"2026-02-01T00:00:00Z"} else {"2026-01-01T00:00:00Z"},"status":"listed","version_type":if id=="RootVer2" {"alpha"} else {"release"}
        })
    };
    for (id, filename) in [
        ("RootVer1", "renderer-1.jar"),
        ("RootVer2", "renderer-2.jar"),
    ] {
        server
            .mock("GET", format!("/version/{id}").as_str())
            .with_body(version(id, filename).to_string())
            .create_async()
            .await;
    }
    server
        .mock("GET", "/project/Root0001/version")
        .match_query(mockito::Matcher::Any)
        .with_body(
            json!([
                version("RootVer2", "renderer-2.jar"),
                version("RootVer1", "renderer-1.jar")
            ])
            .to_string(),
        )
        .create_async()
        .await;
    for (by_role, releases, selected) in [false, true].into_iter().flat_map(|by_role| {
        [
            (by_role, None, "RootVer2"),
            (
                by_role,
                Some(crate::application::cli::CliReleasePolicy::Any),
                "RootVer2",
            ),
            (
                by_role,
                Some(crate::application::cli::CliReleasePolicy::StableOnly),
                "RootVer1",
            ),
            (
                by_role,
                Some(crate::application::cli::CliReleasePolicy::PreferStable),
                "RootVer1",
            ),
        ]
    }) {
        let root = tempfile::tempdir().unwrap();
        fixture(root.path()).await;
        add_with_catalog(
            &session(root.path(), false),
            options("renderer"),
            ProviderCatalog::for_loopback_tests(&server.url(), None),
        )
        .await
        .unwrap();
        let current = project(root.path());
        let mut intent = current.intent().clone();
        intent.dependency_policy = ReleasePolicy::StableOnly;
        let mut lock = current.lock().clone();
        let key = intent.roots.keys().next().unwrap().clone();
        let file = lock.dependencies[&key].files.as_slice()[0].clone();
        let mut place = file.placements.as_slice()[0].clone();
        place.destination = empack_core::path::InstallDestination::parse("mods/menu.jar").unwrap();
        let places = NonEmpty::new(vec![place]).unwrap();
        let authored = intent.roots.get_mut(&key).unwrap();
        authored.selection = DependencySelection::Automatic;
        authored.releases = Some(ReleasePolicy::Any);
        authored.placement = if by_role {
            PlacementIntent::ByFile(BTreeMap::from([(
                FileSlot::parse("primary").unwrap(),
                places.clone(),
            )]))
        } else {
            PlacementIntent::Explicit(places.clone())
        };
        let mut file = file;
        file.placements = places.clone();
        lock.dependencies.get_mut(&key).unwrap().files = NonEmpty::new(vec![file]).unwrap();
        crate::testing::write_authoring(&root.path().join("project/empack.yml"), &intent).unwrap();
        let decoded =
            crate::testing::read_authoring(&root.path().join("project/empack.yml")).unwrap();
        lock.intent_revision = decoded.semantic_revision();
        let current = ResolvedProject::validate(intent, lock, decoded.semantic_revision()).unwrap();
        fs::write(
            root.path().join("project/empack.lock"),
            DocumentCodec.encode_lock(&current).unwrap(),
        )
        .unwrap();
        let project_dir = root.path().join("project");
        let author = fs::read(project_dir.join("empack.yml")).unwrap();
        let before_update = crate::test_support::file_bytes(&project_dir);
        for dry in [true, false] {
            let catalog = ProviderCatalog::for_loopback_tests(&server.url(), None);
            let (host, messages) = session(root.path(), dry).record_status_messages();
            update::update_with_services(
                &host,
                crate::application::cli::UpdateArgs {
                    dependencies: vec![key.as_str().into()],
                    apply: !dry,
                    release_policy: releases,
                    ..Default::default()
                },
                dependencies::AdditionServices {
                    transport: catalog.configure_acquisition(HttpAcquisition::new().unwrap()),
                    catalog,
                    files: DirectFileLimits::default(),
                },
            )
            .await
            .unwrap();
            let messages = messages.lock().unwrap();
            let changed = usize::from(selected == "RootVer2");
            let preview = format!(
                "{}: {}",
                key.as_str(),
                if changed == 1 {
                    "will change"
                } else {
                    "no change"
                }
            );
            assert!(messages.contains(&preview), "{messages:?}");
            let receipt = format!(
                "    Changed  {changed}\n    Kept     {}\nAuthor settings were kept.",
                1 - changed
            );
            for expected in ["Checked 1 dependency", receipt.as_str()] {
                assert_eq!(
                    messages
                        .iter()
                        .filter(|message| message.as_str() == expected)
                        .count(),
                    usize::from(!dry),
                    "{messages:?}"
                );
            }
            if dry {
                assert_eq!(crate::test_support::file_bytes(&project_dir), before_update);
            }
        }
        let updated = project(root.path());
        assert_eq!(updated.intent(), current.intent());
        assert_eq!(fs::read(project_dir.join("empack.yml")).unwrap(), author);
        assert_eq!(updated.lock().runtime, current.lock().runtime);
        assert_eq!(updated.lock().required_edges, current.lock().required_edges);
        assert_eq!(
            updated.lock().dependencies.len(),
            current.lock().dependencies.len()
        );
        assert_eq!(
            updated.intent().roots[&key].releases,
            Some(ReleasePolicy::Any)
        );
        let dependency = &updated.lock().dependencies[&key];
        assert_eq!(
            dependency.selected.as_ref().unwrap().selection,
            empack_core::identity::PinSelector::ModrinthVersion(
                empack_core::identity::ModrinthVersionId::parse(selected).unwrap()
            )
        );
        assert_eq!(dependency.files.as_slice()[0].slot.as_str(), "primary");
        assert_eq!(dependency.files.as_slice()[0].placements, places);
        let before = crate::test_support::file_bytes(&root.path().join("project"));
        for _ in 0..2 {
            synchronize(&session(root.path(), false), false)
                .await
                .unwrap();
        }
        assert_eq!(
            crate::test_support::file_bytes(&root.path().join("project")),
            before
        );
    }
}

mod file_roles;

#[test]
fn search_labels_escape_external_controls_without_changing_provider_identity() {
    use empack_core::identity::{ModrinthProjectId, ProviderProjectId};
    let candidate = ProjectCandidate {
        project: ProviderProjectId::Modrinth(ModrinthProjectId::parse("Root0001").unwrap()),
        title: "Renderer\nFAKE\u{1b}[2J".into(),
        slug: "slug\u{202e}".into(),
        similarity: 0,
        provider_rank: 0,
    };
    let label = search_label(&candidate);
    assert!(label.contains("Root0001"));
    assert!(!label.contains(['\n', '\u{1b}', '\u{202e}']));
}

#[tokio::test]
async fn search_distinguishes_explicit_cancel_and_escape_from_no_matches_without_writes() {
    use crate::application::session_mocks::MockInteractiveProvider;
    let root = tempfile::tempdir().unwrap();
    fixture(root.path()).await;
    for mode in ["cancel", "escape", "empty"] {
        let response = if mode == "escape" { None } else { Some(1) };
        let interactive = MockInteractiveProvider::new().queue_fuzzy_select(response);
        let host = search_session(root.path(), interactive);
        let mut server = mockito::Server::new_async().await;
        let hits = if mode == "empty" {
            json!([])
        } else {
            json!([{"project_id":"Only0001","slug":"renderer","title":"Renderer","project_type":"mod","all_project_types":["mod"],"categories":["fabric"],"versions":["1.21.1"]}])
        };
        let request = server.mock("GET", "/search").match_query(mockito::Matcher::Any)
            .with_body(json!({"total_hits":hits.as_array().unwrap().len(),"offset":0,"limit":20,"hits":hits}).to_string())
            .expect(1).create_async().await;
        let catalog = ProviderCatalog::for_loopback_tests(&server.url(), None);
        let before = crate::test_support::file_bytes(root.path());
        let error = search(
            &host,
            &catalog,
            &project(root.path()),
            "renderer",
            Some(ContentKind::Mod),
            None,
        )
        .await
        .err()
        .unwrap();
        assert_eq!(
            error.is::<crate::application::process_runtime::Interrupted>(),
            mode != "empty",
            "{mode}: {error:#}"
        );
        if mode == "empty" {
            assert!(
                error
                    .to_string()
                    .contains("No matching dependencies found for renderer")
            );
        }
        assert_eq!(crate::test_support::file_bytes(root.path()), before);
        request.assert_async().await;
    }
}
