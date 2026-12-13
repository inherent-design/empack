use super::*;

fn resolved_pin(value: &Value) -> Result<ResolvedPin> {
    fields(value, &["project", "selection"])?;
    let pin = ResolvedPin {
        project: provider(required(value, "project")?)?,
        selection: pin(required(value, "selection")?)?,
    };
    pin.validate()?;
    Ok(pin)
}
fn resolved_pin_value(value: &ResolvedPin) -> Value {
    json!({"project":provider_value(&value.project),"selection":pin_value(&value.selection)})
}
fn expected(value: &Value) -> Result<ExpectedContent> {
    fields(value, &["digests", "size", "accepted-observation"])?;
    Ok(ExpectedContent {
        digests: value
            .get("digests")
            .filter(|v| !v.is_null())
            .map(digest_set)
            .transpose()?,
        size: value
            .get("size")
            .filter(|v| !v.is_null())
            .map(|v| v.as_u64().context("Expected unsigned byte length"))
            .transpose()?,
        accepted_observation: value
            .get("accepted-observation")
            .filter(|v| !v.is_null())
            .map(|v| hash32(v).map(ContentId::from_sha256))
            .transpose()?,
    })
}
fn expected_value(value: &ExpectedContent) -> Value {
    json!({"digests":value.digests.as_ref().map(digests), "size":value.size, "accepted-observation":value.accepted_observation.as_ref().map(|id| hex32(*id.bytes()))})
}
fn acquisition(value: &Value) -> Result<AcquisitionSpec> {
    Ok(match text(required(value, "kind")?)? {
        "provider" => {
            fields(value, &["kind", "pin", "slot", "downloads"])?;
            AcquisitionSpec::Provider {
                pin: resolved_pin(required(value, "pin")?)?,
                slot: FileSlot::parse(text(required(value, "slot")?)?)?,
                alternatives: urls(required(value, "downloads")?)?,
            }
        }
        "provider-archive-member" => {
            fields(value, &["kind", "archive", "member"])?;
            let source = required(value, "archive")?;
            fields(source, &["pin", "slot", "expected", "downloads"])?;
            AcquisitionSpec::ProviderArchiveMember {
                archive: ProviderArchiveSource {
                    pin: resolved_pin(required(source, "pin")?)?,
                    slot: FileSlot::parse(text(required(source, "slot")?)?)?,
                    expected: expected(required(source, "expected")?)?,
                    alternatives: urls(required(source, "downloads")?)?,
                },
                member: path(required(value, "member")?)?,
            }
        }
        "url" => {
            fields(value, &["kind", "downloads"])?;
            AcquisitionSpec::Url(NonEmpty::new(urls(required(value, "downloads")?)?)?)
        }
        "local" => {
            fields(value, &["kind", "path"])?;
            AcquisitionSpec::Local(path(required(value, "path")?)?)
        }
        "embedded" => {
            fields(value, &["kind", "archive", "member"])?;
            AcquisitionSpec::Embedded {
                archive: path(required(value, "archive")?)?,
                member: path(required(value, "member")?)?,
            }
        }
        "manual" => {
            fields(value, &["kind", "pin", "instructions"])?;
            AcquisitionSpec::Manual {
                pin: value
                    .get("pin")
                    .filter(|v| !v.is_null())
                    .map(resolved_pin)
                    .transpose()?,
                instructions: label(required(value, "instructions")?)?.into(),
            }
        }
        _ => bail!("Unknown acquisition kind"),
    })
}
fn acquisition_value(value: &AcquisitionSpec) -> Value {
    match value {
        AcquisitionSpec::Provider {
            pin,
            slot,
            alternatives,
        } => {
            json!({"kind":"provider","pin":resolved_pin_value(pin),"slot":slot.as_str(),"downloads":alternatives})
        }
        AcquisitionSpec::ProviderArchiveMember { archive, member } => {
            json!({"kind":"provider-archive-member", "archive":{"pin":resolved_pin_value(&archive.pin),"slot":archive.slot.as_str(),"expected":expected_value(&archive.expected),"downloads":archive.alternatives}, "member":member.as_str()})
        }
        AcquisitionSpec::Url(values) => json!({"kind":"url","downloads":values.as_slice()}),
        AcquisitionSpec::Local(path) => json!({"kind":"local","path":path.as_str()}),
        AcquisitionSpec::Embedded { archive, member } => {
            json!({"kind":"embedded","archive":archive.as_str(),"member":member.as_str()})
        }
        AcquisitionSpec::Manual { pin, instructions } => {
            json!({"kind":"manual","pin":pin.as_ref().map(resolved_pin_value),"instructions":instructions})
        }
    }
}
fn dependency(value: &Value) -> Result<LockedDependency> {
    fields(
        value,
        &[
            "title",
            "content",
            "identity",
            "selection",
            "files",
            "source-selector",
            "incompatibilities",
        ],
    )?;
    let identity = required(value, "identity")?;
    let identity = match text(required(identity, "kind")?)? {
        "provider" => {
            fields(identity, &["kind", "project"])?;
            ResolvedIdentity::Provider(provider(required(identity, "project")?)?)
        }
        "url" => {
            fields(identity, &["kind", "key"])?;
            ResolvedIdentity::Url(DependencyKey::parse(text(required(identity, "key")?)?)?)
        }
        "local" => {
            fields(identity, &["kind", "key"])?;
            ResolvedIdentity::Local(DependencyKey::parse(text(required(identity, "key")?)?)?)
        }
        _ => bail!("Unknown resolved identity"),
    };
    Ok(LockedDependency {
        incompatibilities: value
            .get("incompatibilities")
            .map(|entries| {
                array(entries)?
                    .iter()
                    .map(|entry| {
                        fields(entry, &["project", "selection"])?;
                        Ok(ProviderIncompatibility {
                            project: entry
                                .get("project")
                                .filter(|v| !v.is_null())
                                .map(provider)
                                .transpose()?,
                            selection: entry
                                .get("selection")
                                .filter(|v| !v.is_null())
                                .map(pin)
                                .transpose()?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default(),
        source_selector: value
            .get("source-selector")
            .filter(|v| !v.is_null())
            .map(provider_selector)
            .transpose()?,
        title: label(required(value, "title")?)?.into(),
        kind: kind(required(value, "content")?)?,
        identity,
        selected: value
            .get("selection")
            .filter(|v| !v.is_null())
            .map(resolved_pin)
            .transpose()?,
        files: NonEmpty::new(
            array(required(value, "files")?)?
                .iter()
                .map(|file| {
                    fields(
                        file,
                        &[
                            "slot",
                            "acquisition",
                            "expected",
                            "placements",
                            "provenance",
                        ],
                    )?;
                    let provenance = required(file, "provenance")?;
                    fields(
                        provenance,
                        &["source", "location", "declared-digests", "conversions"],
                    )?;
                    Ok(ResolvedFile {
                        provenance: Provenance {
                            source: label(required(provenance, "source")?)?.into(),
                            location: optional_text(provenance, "location")?,
                            declared_digests: provenance
                                .get("declared-digests")
                                .filter(|v| !v.is_null())
                                .map(digest_set)
                                .transpose()?,
                            conversions: string_list(required(provenance, "conversions")?)?,
                        },
                        slot: FileSlot::parse(text(required(file, "slot")?)?)?,
                        acquisition: acquisition(required(file, "acquisition")?)?,
                        expected: expected(required(file, "expected")?)?,
                        placements: NonEmpty::new(
                            array(required(file, "placements")?)?
                                .iter()
                                .map(placement)
                                .collect::<Result<_>>()?,
                        )?,
                    })
                })
                .collect::<Result<_>>()?,
        )?,
    })
}
pub(super) fn decode(value: &Value) -> Result<ResolutionLock> {
    fields(
        value,
        &[
            "schema",
            "intent-revision",
            "acceptable-versions",
            "resolver",
            "dependencies",
            "required-edges",
            "coverage",
            "runtime",
            "java-policy",
        ],
    )?;
    ensure!(
        required(value, "schema")?.as_u64() == Some(LOCK_SCHEMA),
        "Unsupported lock schema; expected {LOCK_SCHEMA}"
    );
    let runtime = required(value, "runtime")?;
    fields(runtime, &["minecraft", "loader", "loader-version"])?;
    let game = text(required(runtime, "minecraft")?)?;
    ensure!(
        required(value, "java-policy")? == &java_policy_value(game),
        "Lock Java policy differs from this engine; review Java requirements and synchronize the project"
    );
    Ok(ResolutionLock {
        acceptable_versions: string_list(required(value, "acceptable-versions")?)?
            .iter()
            .map(|value| GameVersion::parse(value))
            .collect::<std::result::Result<_, _>>()?,
        intent_revision: SemanticRevision(hash32(required(value, "intent-revision")?)?),
        resolver: label(required(value, "resolver")?)?.into(),
        dependencies: object(required(value, "dependencies")?)?
            .iter()
            .map(|(key, value)| {
                Ok((
                    DependencyKey::parse(key)?,
                    dependency(value).with_context(|| format!("Locked dependency '{key}'"))?,
                ))
            })
            .collect::<Result<_>>()?,
        required_edges: object(required(value, "required-edges")?)?
            .iter()
            .map(|(key, edges)| {
                let list = string_list(edges)?;
                let set = list
                    .iter()
                    .map(|v| DependencyKey::parse(v))
                    .collect::<std::result::Result<BTreeSet<_>, _>>()?;
                ensure!(list.len() == set.len(), "Duplicate dependency edge");
                Ok((DependencyKey::parse(key)?, set))
            })
            .collect::<Result<_>>()?,
        coverage: object(required(value, "coverage")?)?
            .iter()
            .map(|(key, value)| {
                Ok((
                    DependencyKey::parse(key)?,
                    match text(value)? {
                        "complete" => Coverage::CompleteForSelection,
                        "partial" => Coverage::Partial,
                        "unknown" => Coverage::Unknown,
                        _ => bail!("Unknown dependency coverage"),
                    },
                ))
            })
            .collect::<Result<_>>()?,
        runtime: RuntimeResolution {
            minecraft: GameVersion::parse(text(required(runtime, "minecraft")?)?)?,
            loader: loader(required(runtime, "loader")?)?,
            loader_version: optional_text(runtime, "loader-version")?
                .map(|v| LoaderVersion::parse(&v))
                .transpose()?,
        },
    })
}
pub(super) fn encode(lock: &ResolutionLock) -> Value {
    let dependencies: BTreeMap<_,_> = lock.dependencies.iter().map(|(key,dep)| {
        let identity = match &dep.identity { ResolvedIdentity::Provider(project)=>json!({"kind":"provider","project":provider_value(project)}), ResolvedIdentity::Url(key)=>json!({"kind":"url","key":key.as_str()}), ResolvedIdentity::Local(key)=>json!({"kind":"local","key":key.as_str()}) };
        let files: Vec<_> = dep.files.as_slice().iter().map(|file| {
            let mut value = file_evidence(file);
            value["placements"] = json!(file.placements.as_slice().iter().map(placement_value).collect::<Vec<_>>());
            value
        }).collect();
        (key.as_str(),json!({"incompatibilities":dep.incompatibilities.iter().map(|entry| json!({"project":entry.project.as_ref().map(provider_value),"selection":entry.selection.as_ref().map(pin_value)})).collect::<Vec<_>>(),"source-selector":dep.source_selector.as_ref().map(provider_selector_value),"title":dep.title,"content":kind_name(dep.kind),"identity":identity,"selection":dep.selected.as_ref().map(resolved_pin_value),"files":files}))
    }).collect();
    json!({"schema":LOCK_SCHEMA,"java-policy":java_policy_value(lock.runtime.minecraft.as_str()),"acceptable-versions":lock.acceptable_versions.iter().map(GameVersion::as_str).collect::<Vec<_>>(),"intent-revision":hex32(lock.intent_revision.0),"resolver":lock.resolver,"dependencies":dependencies,
        "required-edges":lock.required_edges.iter().map(|(key,values)|(key.as_str(),values.iter().map(DependencyKey::as_str).collect::<Vec<_>>())).collect::<BTreeMap<_,_>>(),
        "coverage":lock.coverage.iter().map(|(key,value)|(key.as_str(),match value {Coverage::CompleteForSelection=>"complete",Coverage::Partial=>"partial",Coverage::Unknown=>"unknown"})).collect::<BTreeMap<_,_>>(),
        "runtime":{"minecraft":lock.runtime.minecraft.as_str(),"loader":loader_name(lock.runtime.loader),"loader-version":lock.runtime.loader_version.as_ref().map(LoaderVersion::as_str)}})
}

fn java_policy_value(game: &str) -> Value {
    let policy = empack_core::java::JavaPolicy::for_game(game);
    json!({"id":empack_core::java::POLICY_ID,"metadata-revision":empack_core::java::metadata_revision_for_game(game),
        "historical-minimum":policy.historical_minimum(),"required-minimum":policy.required_minimum(),
        "supported":policy.supported(),"recommended":policy.recommended()})
}

/// Shared wire evidence for lock persistence and semantic before/after reports.
pub(crate) fn file_evidence(file: &ResolvedFile) -> Value {
    json!({
        "slot": file.slot.as_str(),
        "acquisition": acquisition_value(&file.acquisition),
        "expected": expected_value(&file.expected),
        "provenance": {
            "source": file.provenance.source,
            "location": file.provenance.location,
            "declared-digests": file.provenance.declared_digests.as_ref().map(digests),
            "conversions": file.provenance.conversions,
        },
    })
}
