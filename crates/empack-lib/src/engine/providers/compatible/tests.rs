use super::*;
use crate::engine::{
    resources::ResourceGovernor,
    runtime::{OperationOutcome, OperationRuntime},
};
use empack_core::identity::CurseForgeProjectId;
use serde_json::json;

fn mr_project() -> CanonicalProject {
    modrinth::project(
        &serde_json::to_vec(
            &json!({"id":"AANobbMI","slug":"assets","title":"Assets","project_type":"mod"}),
        )
        .unwrap(),
    )
    .unwrap()
}
fn request(project: &CanonicalProject, policy: ReleasePolicy) -> CompatibleRequest {
    CompatibleRequest {
        project: project.id.clone(),
        kind: project.kinds.as_slice()[0],
        game_versions: NonEmpty::new(vec![
            GameVersion::parse("1.20.1").unwrap(),
            GameVersion::parse("1.20").unwrap(),
        ])
        .unwrap(),
        loader: LoaderKind::Fabric,
        releases: policy,
    }
}
fn version(id: &str, channel: &str, date: &str, game: &str, loader: &str) -> Value {
    json!({"id":id,"project_id":"AANobbMI","version_type":channel,"date_published":date,"status":"listed",
        "game_versions":[game],"loaders":[loader],"dependencies":[],"files":[{"filename":"assets.jar","primary":true,"size":7,
        "hashes":{"sha512":"11".repeat(64)},"url":"https://example.com/assets.jar"}]})
}
fn page(project: &CanonicalProject, policy: ReleasePolicy, versions: Vec<Value>) -> Page {
    parse_page(
        CatalogScanOptions::new(CatalogScanMode::Observe),
        project,
        &request(project, policy),
        &serde_json::to_vec(&versions).unwrap(),
        0,
        100,
        &Cancellation::default(),
    )
    .unwrap()
}
#[test]
fn stable_and_beta_selects_newest_eligible_release_without_implicitly_admitting_alpha() {
    let project = mr_project();
    let records = vec![
        version(
            "stable01",
            "release",
            "2025-01-01T00:00:00Z",
            "1.20.1",
            "fabric",
        ),
        version(
            "beta0001",
            "beta",
            "2025-02-01T00:00:00Z",
            "1.20.1",
            "fabric",
        ),
        version(
            "alpha001",
            "alpha",
            "2025-03-01T00:00:00Z",
            "1.20.1",
            "fabric",
        ),
    ];
    for reversed in [false, true] {
        for (policy, expected) in [
            (ReleasePolicy::StableAndBeta, "beta0001"),
            (ReleasePolicy::StableOnly, "stable01"),
            (ReleasePolicy::PreferStable, "stable01"),
            (ReleasePolicy::Any, "alpha001"),
        ] {
            let mut values = records.clone();
            if reversed {
                values.reverse();
            }
            let mut result = page(&project, policy, values);
            result.candidates.sort_by(|a, b| a.rank.cmp(&b.rank));
            assert_eq!(
                result.candidates[0].selected.resolution.pin.selection,
                project.id.parse_pin(expected).unwrap()
            );
        }
    }
    let mut newer_stable = records.clone();
    newer_stable.push(version(
        "stable02",
        "release",
        "2025-04-01T00:00:00Z",
        "1.20.1",
        "fabric",
    ));
    let mut result = page(&project, ReleasePolicy::StableAndBeta, newer_stable);
    result.candidates.sort_by(|a, b| a.rank.cmp(&b.rank));
    assert_eq!(
        result.candidates[0].selected.resolution.pin.selection,
        project.id.parse_pin("stable02").unwrap()
    );
    assert!(
        page(
            &project,
            ReleasePolicy::StableAndBeta,
            vec![records[2].clone()]
        )
        .candidates
        .is_empty()
    );
    let result = parse_page(
        CatalogScanOptions::new(CatalogScanMode::Choose),
        &project,
        &request(&project, ReleasePolicy::StableAndBeta),
        &serde_json::to_vec(&records).unwrap(),
        0,
        100,
        &Cancellation::default(),
    )
    .unwrap();
    assert!(
        result
            .choices
            .iter()
            .all(|(_, value)| value.channel != ReleaseChannel::Alpha)
    );
    assert_eq!(ReleasePolicy::default(), ReleasePolicy::StableAndBeta);
}

#[test]
fn selection_orders_instants_and_explicit_policy_not_response_order_or_semver() {
    let project = mr_project();
    for (policy, selected) in [
        (ReleasePolicy::Any, "alpha001"),
        (ReleasePolicy::StableOnly, "stable02"),
        (ReleasePolicy::PreferStable, "stable02"),
    ] {
        let mut parsed = page(
            &project,
            policy,
            vec![
                version(
                    "stable01",
                    "release",
                    "2025-01-01T01:00:00+01:00",
                    "1.20.1",
                    "fabric",
                ),
                version(
                    "wrong001",
                    "release",
                    "2026-01-01T00:00:00Z",
                    "1.20.1",
                    "forge",
                ),
                version(
                    "oldgame1",
                    "release",
                    "2026-01-01T00:00:00Z",
                    "1.20",
                    "fabric",
                ),
                version(
                    "alpha001",
                    "alpha",
                    "2025-02-01T00:00:00Z",
                    "1.20.1",
                    "fabric",
                ),
                version(
                    "stable02",
                    "release",
                    "2025-01-01T00:00:00.001Z",
                    "1.20.1",
                    "fabric",
                ),
            ],
        );
        parsed.candidates.sort_by(|a, b| a.rank.cmp(&b.rank));
        assert_eq!(
            parsed.candidates[0].selected.resolution.pin.selection,
            project.id.parse_pin(selected).unwrap()
        );
        assert_eq!(
            parsed.candidates[0].selected.matched_game.as_str(),
            "1.20.1"
        );
    }
    assert!(
        page(
            &project,
            ReleasePolicy::StableOnly,
            vec![version(
                "alpha001",
                "alpha",
                "2025-01-01T00:00:00Z",
                "1.20.1",
                "fabric"
            )]
        )
        .candidates
        .is_empty()
    );
    assert_eq!(
        page(
            &project,
            ReleasePolicy::PreferStable,
            vec![version(
                "alpha001",
                "alpha",
                "2025-01-01T00:00:00Z",
                "1.20.1",
                "fabric"
            )]
        )
        .candidates
        .len(),
        1
    );
}
#[test]
fn resource_packs_ignore_mod_loader_but_keep_visibility_and_game_checks() {
    let mut project = mr_project();
    project.kinds = NonEmpty::new(vec![ContentKind::ResourcePack]).unwrap();
    let mut hidden = version(
        "hidden01",
        "release",
        "2025-01-01T00:00:00Z",
        "1.20.1",
        "minecraft",
    );
    hidden["status"] = json!("unlisted");
    let parsed = page(
        &project,
        ReleasePolicy::Any,
        vec![
            hidden,
            version(
                "oldgame1",
                "release",
                "2025-01-01T00:00:00Z",
                "1.19.4",
                "minecraft",
            ),
            version(
                "assets01",
                "release",
                "2025-01-01T00:00:00Z",
                "1.20.1",
                "minecraft",
            ),
        ],
    );
    assert_eq!(parsed.candidates.len(), 1);
    assert_eq!(
        parsed.candidates[0].selected.resolution.kinds.as_slice(),
        &[ContentKind::ResourcePack]
    );
    assert_eq!(
        parsed.candidates[0].selected.resolution.files.as_slice()[0]
            .expected
            .size,
        Some(7)
    );
}
#[test]
fn malformed_dates_wrong_ownership_and_entry_overflow_cannot_select_a_file() {
    let project = mr_project();
    let request = request(&project, ReleasePolicy::Any);
    let original = version(
        "assets01",
        "release",
        "2025-01-01T00:00:00Z",
        "1.20.1",
        "fabric",
    );
    for (field, value) in [
        ("date_published", "yesterday"),
        ("project_id", "BADOWNER"),
        ("version_type", "unknown"),
        ("status", "unexpected-status"),
        ("id", "invalid identity"),
    ] {
        let mut bad = original.clone();
        bad[field] = json!(value);
        let error = parse_page(
            CatalogScanOptions::new(CatalogScanMode::Observe),
            &project,
            &request,
            &serde_json::to_vec(&vec![bad]).unwrap(),
            0,
            1,
            &Cancellation::default(),
        )
        .err()
        .unwrap();
        let problem = error.downcast_ref::<ProviderRecordProblem>().unwrap();
        assert_eq!(problem.field, field);
        assert!(
            !problem.to_string().contains(value),
            "must not echo invalid provider values"
        );
        assert!(matches!(
            error.downcast_ref::<CatalogError>(),
            Some(CatalogError::InvalidRecord | CatalogError::Identity)
        ));
    }
    assert!(
        parse_page(
            CatalogScanOptions::new(CatalogScanMode::Observe),
            &project,
            &request,
            &serde_json::to_vec(&vec![original]).unwrap(),
            0,
            0,
            &Cancellation::default()
        )
        .is_err()
    );
}
#[test]
fn malformed_version_diagnostics_identify_the_record_or_missing_field() {
    let project = mr_project();
    let request = request(&project, ReleasePolicy::Any);
    let original = version(
        "assets01",
        "release",
        "2025-01-01T00:00:00Z",
        "1.20.1",
        "fabric",
    );
    for file_error in [false, true] {
        let mut bad = original.clone();
        if file_error {
            bad["files"][0]["filename"] = Value::Null;
        } else {
            bad["date_published"] = Value::Null;
        }
        let error = parse_page(
            CatalogScanOptions::new(CatalogScanMode::Observe),
            &project,
            &request,
            &serde_json::to_vec(&vec![bad]).unwrap(),
            0,
            1,
            &Cancellation::default(),
        )
        .err()
        .unwrap();
        assert!(matches!(
            error.downcast_ref::<CatalogError>(),
            Some(CatalogError::InvalidRecord)
        ));
        assert_eq!(
            error.downcast_ref::<ProviderRecordProblem>().unwrap().field,
            if file_error {
                "files[0].filename"
            } else {
                "date_published"
            }
        );
        let diagnostic = format!("{error:#}");
        if file_error {
            assert!(
                diagnostic.contains("Invalid Modrinth version assets01"),
                "{diagnostic}"
            );
            assert!(diagnostic.contains("AANobbMI"), "{diagnostic}");
        } else {
            assert!(
                diagnostic.contains("Provider field date_published"),
                "{diagnostic}"
            );
        }
    }
}
fn cf_project() -> Value {
    json!({"data":{"id":123,"gameId":432,"slug":"assets","name":"Assets","classId":6}})
}
fn cf_file(id: u64, channel: u64, date: &str) -> Value {
    json!({"id":id,"gameId":432,"modId":123,"releaseType":channel,"fileDate":date,"isAvailable":true,
        "fileName":"assets.jar","fileLength":7,"downloadUrl":null,"hashes":[{"algo":2,"value":"11".repeat(16)}],"gameVersions":["1.20.1","Fabric"],"dependencies":[]})
}
fn cf_page(index: usize, file: Value) -> Value {
    json!({"data":[file],"pagination":{"index":index,"pageSize":1,"resultCount":1,"totalCount":2}})
}
fn limits() -> SelectionLimits {
    SelectionLimits {
        catalog: CatalogLimits {
            response_bytes: 4096,
            transfer_bytes: 16384,
            deadline: Duration::from_secs(3),
        },
        candidates: 10,
        pages: 4,
    }
}
type Outcome = Arc<OperationOutcome<Result<RetainedOutput<CompatibleSelection>>>>;
async fn resolve(
    catalog: ProviderCatalog,
    request: CompatibleRequest,
    limits: SelectionLimits,
) -> (Outcome, ResourceGovernor) {
    let governor = ResourceGovernor::new(ResourceRequest {
        jobs: 1,
        memory_bytes: 1 << 20,
        open_files: 4,
        ..Default::default()
    });
    let runtime = OperationRuntime::new(governor.clone(), 1);
    let mut handle = runtime
        .start(move |mut scope| async move {
            Ok(catalog
                .resolve_compatible(&mut scope, request, limits)
                .await)
        })
        .unwrap();
    let outcome = handle.wait().await;
    runtime.release_completed(handle.id());
    runtime.shutdown().await;
    (outcome, governor)
}
#[tokio::test]
async fn curseforge_pagination_is_complete_or_fails_without_a_partial_selection() {
    for (page_limit, conflicting) in [(4, false), (1, false), (4, true)] {
        let mut server = mockito::Server::new_async().await;
        let project = server
            .mock("GET", "/mods/123")
            .with_body(cf_project().to_string())
            .create_async()
            .await;
        let query = |index: usize| {
            mockito::Matcher::AllOf(vec![
                mockito::Matcher::UrlEncoded("gameVersion".into(), "1.20.1".into()),
                mockito::Matcher::UrlEncoded("index".into(), index.to_string()),
                mockito::Matcher::UrlEncoded("pageSize".into(), "50".into()),
            ])
        };
        let first = server
            .mock("GET", "/mods/123/files")
            .match_query(query(0))
            .with_body(cf_page(0, cf_file(10, 3, "2025-02-01T00:00:00Z")).to_string())
            .create_async()
            .await;
        let second = server
            .mock("GET", "/mods/123/files")
            .match_query(query(1))
            .with_body(
                cf_page(
                    1,
                    cf_file(if conflicting { 10 } else { 11 }, 1, "2025-01-01T00:00:00Z"),
                )
                .to_string(),
            )
            .expect(if page_limit == 1 { 0 } else { 1 })
            .create_async()
            .await;
        let request = CompatibleRequest {
            project: ProviderProjectId::CurseForge(CurseForgeProjectId::parse("123").unwrap()),
            kind: ContentKind::Mod,
            game_versions: NonEmpty::new(vec![GameVersion::parse("1.20.1").unwrap()]).unwrap(),
            loader: LoaderKind::Fabric,
            releases: ReleasePolicy::PreferStable,
        };
        let catalog =
            ProviderCatalog::for_loopback_tests(&server.url(), Some("fixture-key".into()));
        let (outcome, governor) = resolve(
            catalog,
            request,
            SelectionLimits {
                pages: page_limit,
                ..limits()
            },
        )
        .await;
        if page_limit == 1 || conflicting {
            assert!(matches!(&*outcome, OperationOutcome::Completed(Err(_))));
            assert_eq!(governor.status().reserved, ResourceRequest::default());
        } else {
            let OperationOutcome::Completed(Ok(selected)) = &*outcome else {
                panic!("selection failed")
            };
            assert_eq!(
                selected.resolution.pin.selection,
                selected.resolution.project.id.parse_pin("11").unwrap()
            );
            assert_eq!(selected.channel, ReleaseChannel::Release);
            assert!(
                selected.resolution.files.as_slice()[0]
                    .alternatives
                    .is_empty()
            );
            assert!(governor.status().reserved.memory_bytes > 0);
        }
        project.assert_async().await;
        first.assert_async().await;
        second.assert_async().await;
        drop(outcome);
        assert_eq!(governor.status().reserved, ResourceRequest::default());
    }
}
#[tokio::test]
async fn modrinth_query_has_no_changelog_and_enforces_cumulative_byte_limits() {
    for small_limit in [false, true] {
        let mut server = mockito::Server::new_async().await;
        let project = server
            .mock("GET", "/project/AANobbMI")
            .with_body(
                json!({"id":"AANobbMI","slug":"assets","title":"Assets","project_type":"mod"})
                    .to_string(),
            )
            .create_async()
            .await;
        let versions = server
            .mock("GET", "/project/AANobbMI/version")
            .match_query(mockito::Matcher::AllOf(vec![
                mockito::Matcher::UrlEncoded(
                    "game_versions".into(),
                    "[\"1.20.1\",\"1.20\"]".into(),
                ),
                mockito::Matcher::UrlEncoded("include_changelog".into(), "false".into()),
            ]))
            .with_body(
                serde_json::to_vec(&vec![
                    version(
                        "assets01",
                        "release",
                        "2025-01-01T00:00:00Z",
                        "1.20.1",
                        "fabric",
                    ),
                    version(
                        "assets02",
                        "release",
                        "2025-02-01T00:00:00Z",
                        "1.20.1",
                        "fabric",
                    ),
                ])
                .unwrap(),
            )
            .create_async()
            .await;
        let mut limits = limits();
        if small_limit {
            limits.catalog.transfer_bytes = 200;
        }
        let (outcome, governor) = resolve(
            ProviderCatalog::for_loopback_tests(&server.url(), None),
            request(&mr_project(), ReleasePolicy::Any),
            limits,
        )
        .await;
        if small_limit {
            assert!(
                matches!(&*outcome, OperationOutcome::Completed(Err(error)) if matches!(error.downcast_ref::<CatalogError>(), Some(CatalogError::Limit)))
            );
        } else {
            let OperationOutcome::Completed(Ok(selected)) = &*outcome else {
                panic!("compatible query failed")
            };
            assert_eq!(
                selected.resolution.pin.selection,
                selected
                    .resolution
                    .project
                    .id
                    .parse_pin("assets02")
                    .unwrap()
            );
        }
        project.assert_async().await;
        versions.assert_async().await;
        drop(outcome);
        assert_eq!(governor.status().reserved, ResourceRequest::default());
    }
}

#[tokio::test]
async fn alternate_game_queries_share_identity_evidence_and_never_guess_from_a_partial_catalog() {
    for conflicting in [false, true] {
        let mut server = mockito::Server::new_async().await;
        let project = server
            .mock("GET", "/mods/123")
            .with_body(cf_project().to_string())
            .create_async()
            .await;
        let mut file = cf_file(10, 1, "2025-01-01T00:00:00Z");
        file["gameVersions"] = json!(["1.20.1", "1.20", "Fabric"]);
        let first = server.mock("GET", "/mods/123/files").match_query(mockito::Matcher::UrlEncoded("gameVersion".into(), "1.20.1".into()))
            .with_body(json!({"data":[file.clone()],"pagination":{"index":0,"pageSize":50,"resultCount":1,"totalCount":1}}).to_string()).create_async().await;
        file["downloadCount"] = json!(9876);
        if conflicting {
            file["hashes"][0]["value"] = json!("22".repeat(16));
        }
        let second = server.mock("GET", "/mods/123/files").match_query(mockito::Matcher::UrlEncoded("gameVersion".into(), "1.20".into()))
            .with_body(json!({"data":[file],"pagination":{"index":0,"pageSize":50,"resultCount":1,"totalCount":1}}).to_string()).create_async().await;
        let canonical =
            curseforge::project(&serde_json::to_vec(&cf_project()).unwrap(), false).unwrap();
        let (outcome, governor) = resolve(
            ProviderCatalog::for_loopback_tests(&server.url(), Some("fixture-key".into())),
            request(&canonical, ReleasePolicy::Any),
            limits(),
        )
        .await;
        if conflicting {
            assert!(matches!(&*outcome, OperationOutcome::Completed(Err(_))));
        } else {
            let OperationOutcome::Completed(Ok(selected)) = &*outcome else {
                panic!("alternate query failed")
            };
            assert_eq!(selected.matched_game.as_str(), "1.20.1");
        }
        first.assert_async().await;
        second.assert_async().await;
        project.assert_async().await;
        drop(outcome);
        assert_eq!(governor.status().reserved, ResourceRequest::default());
    }
}

#[test]
fn unavailable_records_need_identity_but_not_downloadable_file_evidence() {
    let mr = mr_project();
    let cf = curseforge::project(&serde_json::to_vec(&cf_project()).unwrap(), false).unwrap();
    for project in [mr, cf] {
        let (eligible, mut unavailable) = match &project.id {
            ProviderProjectId::Modrinth(_) => {
                let eligible = version(
                    "valid001",
                    "release",
                    "2025-01-01T00:00:00Z",
                    "1.20.1",
                    "fabric",
                );
                let mut unavailable = version(
                    "hidden01",
                    "release",
                    "2026-01-01T00:00:00Z",
                    "1.20.1",
                    "fabric",
                );
                unavailable["status"] = json!("archived");
                unavailable["files"] = json!([]);
                (eligible, unavailable)
            }
            ProviderProjectId::CurseForge(_) => {
                let eligible = cf_file(10, 1, "2025-01-01T00:00:00Z");
                let mut unavailable = cf_file(11, 1, "2026-01-01T00:00:00Z");
                unavailable["isAvailable"] = json!(false);
                unavailable["hashes"] = json!([]);
                (eligible, unavailable)
            }
        };
        let encode = |rows: Vec<Value>| {
            match &project.id {
            ProviderProjectId::Modrinth(_) => serde_json::to_vec(&rows).unwrap(),
            ProviderProjectId::CurseForge(_) => serde_json::to_vec(&json!({"pagination":{"index":0,"pageSize":50,"resultCount":rows.len(),"totalCount":rows.len()},"data":rows})).unwrap(),
        }
        };
        let request = request(&project, ReleasePolicy::Any);
        let parsed = parse_page(
            CatalogScanOptions::new(CatalogScanMode::Observe),
            &project,
            &request,
            &encode(vec![unavailable.clone(), eligible.clone()]),
            0,
            2,
            &Cancellation::default(),
        )
        .unwrap();
        assert_eq!(parsed.candidates.len(), 1);
        assert_eq!(parsed.count, 2);
        assert_eq!(parsed.seen.len(), 2);
        match &project.id {
            ProviderProjectId::Modrinth(_) => unavailable["project_id"] = json!("BADOWNER"),
            ProviderProjectId::CurseForge(_) => unavailable["modId"] = json!(999),
        }
        assert!(
            parse_page(
                CatalogScanOptions::new(CatalogScanMode::Observe),
                &project,
                &request,
                &encode(vec![unavailable, eligible]),
                0,
                2,
                &Cancellation::default()
            )
            .is_err()
        );
    }
}

#[tokio::test]
async fn mixed_modrinth_projects_select_datapack_versions_without_becoming_mods() {
    let mut server = mockito::Server::new_async().await;
    server.mock("GET","/project/AANobbMI").with_body(json!({"id":"AANobbMI","slug":"terrain","title":"Terrain","project_type":"mod","loaders":["datapack","fabric","forge"]}).to_string()).create_async().await;
    server
        .mock("GET", "/project/AANobbMI/version")
        .match_query(mockito::Matcher::Any)
        .with_body(
            json!([
                version(
                    "datapk01",
                    "release",
                    "2025-01-01T00:00:00Z",
                    "1.20.1",
                    "datapack"
                ),
                version(
                    "modded01",
                    "release",
                    "2026-01-01T00:00:00Z",
                    "1.20.1",
                    "fabric"
                )
            ])
            .to_string(),
        )
        .create_async()
        .await;
    let mut request = request(&mr_project(), ReleasePolicy::Any);
    request.kind = ContentKind::DataPack;
    request.loader = LoaderKind::Vanilla;
    let (outcome, _) = resolve(
        ProviderCatalog::for_loopback_tests(&server.url(), None),
        request,
        limits(),
    )
    .await;
    let OperationOutcome::Completed(Ok(selected)) = &*outcome else {
        panic!("mixed project lost its datapack selection")
    };
    assert_eq!(
        selected.resolution.pin.selection,
        selected
            .resolution
            .pin
            .project
            .parse_pin("datapk01")
            .unwrap()
    );
}

#[tokio::test]
async fn assessment_distinguishes_policy_compatibility_and_complete_upstream_observation() {
    let mut server = mockito::Server::new_async().await;
    let project = server
        .mock("GET", "/project/AANobbMI")
        .with_body(
            json!({"id":"AANobbMI","slug":"assets","title":"Assets","project_type":"mod"})
                .to_string(),
        )
        .create_async()
        .await;
    let versions = server
        .mock("GET", "/project/AANobbMI/version")
        .match_query("include_changelog=false")
        .with_body(
            json!([
                version(
                    "stable01",
                    "release",
                    "2025-01-01T00:00:00Z",
                    "1.20.1",
                    "fabric"
                ),
                version(
                    "beta0001",
                    "beta",
                    "2025-02-01T00:00:00Z",
                    "1.20.1",
                    "fabric"
                ),
                version(
                    "future01",
                    "release",
                    "2025-03-01T00:00:00Z",
                    "1.21.1",
                    "neoforge"
                )
            ])
            .to_string(),
        )
        .create_async()
        .await;
    let catalog = ProviderCatalog::for_loopback_tests(&server.url(), None);
    let governor = ResourceGovernor::new(ResourceRequest {
        jobs: 8,
        memory_bytes: 64 << 20,
        open_files: 32,
        scratch_bytes: 64 << 20,
    });
    let runtime = OperationRuntime::new(governor.clone(), 1);
    let mut handle = runtime
        .start(move |mut scope| async move {
            Ok(catalog
                .assess_versions(
                    &mut scope,
                    request(&mr_project(), ReleasePolicy::StableOnly),
                    limits(),
                )
                .await)
        })
        .unwrap();
    let outcome = handle.wait().await;
    runtime.release_completed(handle.id());
    runtime.shutdown().await;
    let OperationOutcome::Completed(Ok(view)) = &*outcome else {
        panic!("assessment failed")
    };
    assert_eq!(view.observed_records, 3);
    for (value, expected) in [
        (&view.permitted, "stable01"),
        (&view.compatible, "beta0001"),
        (&view.upstream, "future01"),
    ] {
        assert_eq!(
            value.as_ref().unwrap().pin.selection,
            mr_project().id.parse_pin(expected).unwrap()
        );
    }
    assert!(governor.status().reserved.memory_bytes > 0);
    drop(handle);
    drop(outcome);
    assert_eq!(governor.status().reserved, ResourceRequest::default());
    project.assert_async().await;
    versions.assert_async().await;
}

#[tokio::test]
async fn assessment_never_returns_partial_curseforge_pages_as_latest() {
    for page_limit in [1, 2] {
        let mut server = mockito::Server::new_async().await;
        server
            .mock("GET", "/mods/123")
            .with_body(cf_project().to_string())
            .create_async()
            .await;
        server
            .mock("GET", "/mods/123/files")
            .match_query("index=0&pageSize=50")
            .with_body(cf_page(0, cf_file(10, 1, "2025-01-01T00:00:00Z")).to_string())
            .create_async()
            .await;
        let second = server
            .mock("GET", "/mods/123/files")
            .match_query("index=1&pageSize=50")
            .with_body(cf_page(1, cf_file(11, 1, "2025-02-01T00:00:00Z")).to_string())
            .expect(usize::from(page_limit > 1))
            .create_async()
            .await;
        let catalog =
            ProviderCatalog::for_loopback_tests(&server.url(), Some("fixture-key".into()));
        let canonical =
            curseforge::project(&serde_json::to_vec(&cf_project()).unwrap(), false).unwrap();
        let governor = ResourceGovernor::new(ResourceRequest {
            jobs: 8,
            memory_bytes: 64 << 20,
            open_files: 32,
            scratch_bytes: 64 << 20,
        });
        let runtime = OperationRuntime::new(governor.clone(), 1);
        let mut handle = runtime
            .start(move |mut scope| async move {
                Ok(catalog
                    .assess_versions(
                        &mut scope,
                        request(&canonical, ReleasePolicy::Any),
                        SelectionLimits {
                            pages: page_limit,
                            ..limits()
                        },
                    )
                    .await)
            })
            .unwrap();
        let outcome = handle.wait().await;
        runtime.release_completed(handle.id());
        runtime.shutdown().await;
        if page_limit == 1 {
            assert!(
                matches!(&*outcome, OperationOutcome::Completed(Err(error)) if matches!(error.downcast_ref::<CatalogError>(), Some(CatalogError::Limit)))
            );
        } else {
            let OperationOutcome::Completed(Ok(view)) = &*outcome else {
                panic!("complete scan failed")
            };
            assert_eq!(
                view.upstream.as_ref().unwrap().pin.selection,
                ProviderProjectId::CurseForge(CurseForgeProjectId::parse("123").unwrap())
                    .parse_pin("11")
                    .unwrap()
            );
        }
        drop(handle);
        drop(outcome);
        assert_eq!(governor.status().reserved, ResourceRequest::default());
        second.assert_async().await;
    }
}

#[test]
fn explicit_version_choices_keep_eligible_prereleases_without_weakening_admission() {
    let project = mr_project();
    let request = request(&project, ReleasePolicy::StableOnly);
    let versions = vec![
        version(
            "stable01",
            "release",
            "2026-01-01T00:00:00Z",
            "1.20.1",
            "fabric",
        ),
        version(
            "beta0001",
            "beta",
            "2026-02-01T00:00:00Z",
            "1.20.1",
            "fabric",
        ),
        version(
            "other001",
            "release",
            "2026-03-01T00:00:00Z",
            "1.21.1",
            "fabric",
        ),
    ];
    let bytes = serde_json::to_vec(&versions).unwrap();
    let parsed = parse_page(
        CatalogScanOptions::new(CatalogScanMode::Choose),
        &project,
        &request,
        &bytes,
        0,
        3,
        &Cancellation::default(),
    )
    .unwrap();
    assert_eq!(parsed.count, 3);
    assert_eq!(parsed.candidates.len(), 1);
    assert_eq!(
        parsed.candidates[0].selected.resolution.pin.selection,
        project.id.parse_pin("stable01").unwrap()
    );
    let choices: Vec<_> = parsed
        .choices
        .iter()
        .map(|(_, value)| value.pin.selection.clone())
        .collect();
    assert_eq!(
        choices,
        [
            project.id.parse_pin("stable01").unwrap(),
            project.id.parse_pin("beta0001").unwrap()
        ]
    );
    assert!(
        parse_page(
            CatalogScanOptions::new(CatalogScanMode::Choose),
            &project,
            &request,
            &bytes,
            0,
            2,
            &Cancellation::default()
        )
        .is_err()
    );
    let mut malformed = versions;
    malformed[1]["files"] = json!([]);
    let error = parse_page(
        CatalogScanOptions::new(CatalogScanMode::Choose),
        &project,
        &request,
        &serde_json::to_vec(&malformed).unwrap(),
        0,
        3,
        &Cancellation::default(),
    )
    .err()
    .unwrap();
    assert!(error.is::<CatalogError>());
    assert!(format!("{error:#}").contains("files"));
}
