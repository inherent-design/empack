"""Acceptance cases and required variants, independent of suite scheduling."""
from .classification import BOUNDARIES
from .consumer import PRISM_TEST, PRISM_BINDING
from .authoring_schema import TEST_ID as SCHEMA_TEST, BINDING as SCHEMA_BINDING
from .evidence import aggregate_outcomes
from .acceptance import procedures
import json
from .python_tests import ROOT, BINDINGS, PLATFORMS
from .doctests import BINDINGS as DOCTEST_BINDINGS, MODES, TARGETS as DOCTEST_TARGETS


def validate_requirements(document):
    if document["schema"] != 1:
        raise ValueError("Unsupported requirement schema")
    requirements, cases = set(), set()
    for row in document["requirements"]:
        if row["id"] in requirements:
            raise ValueError(f"Duplicate requirement: {row['id']}")
        requirements.add(row["id"])
        state = row["case_bindings_status"]
        if state not in {"pending", "partial", "complete"}:
            raise ValueError(f"Unknown binding status: {row['id']}")
        if (state == "pending") != (not row["cases"]):
            raise ValueError(f"Binding status disagrees with concrete cases: {row['id']}")
        if not row["evidence_tiers"] or not set(row["evidence_tiers"]) <= BOUNDARIES:
            raise ValueError(f"Unknown evidence boundary: {row['id']}")
        for case in row["cases"]:
            if case["id"] in cases:
                raise ValueError(f"Duplicate case: {case['id']}")
            cases.add(case["id"])
            if case["boundary"] not in row["evidence_tiers"]:
                raise ValueError(f"Case uses an unrelated evidence boundary: {case['id']}")
            platforms, features = case["required_platforms"], case["required_product_features"]
            if (not platforms or not features or len(set(platforms)) != len(platforms)
                    or len(set(features)) != len(features)
                    or not set(platforms) <= {"linux", "macos", "windows"}
                    or not (set(features) <= {"default", "telemetry"}
                            or features == ["independent"] and case["boundary"] == "C"
                            and case["test_ids"] == [PRISM_TEST]
                            or features == ["independent"] and case["boundary"] in {"U", "H", "N", "X"}
                            and all(identity.startswith("python::") for identity in case["test_ids"])
                            or features == ["independent"] and case["boundary"] == "U"
                            and all(identity.startswith("doctest::") for identity in case["test_ids"]))):
                raise ValueError(f"Case has no required execution variants: {case['id']}")
            doctest = any(identity.startswith("doctest::") for identity in case["test_ids"])
            if doctest:
                graphs = case.get("required_test_features", [])
                if (features != ["independent"] or case["boundary"] != "U"
                        or not all(identity.startswith("doctest::") for identity in case["test_ids"])
                        or not graphs or len(set(graphs)) != len(graphs) or not set(graphs) <= {"minimal", "all"}
                        or case.get("doctest_mode") not in MODES.values()):
                    raise ValueError("Doctest cases require explicit modes and test graphs, independent of product builds")
            elif "required_test_features" in case or "doctest_mode" in case:
                raise ValueError("Rustdoc mode/graph selectors require a doctest case")
            if "required_targets" in case:
                targets = case["required_targets"]
                if (case["boundary"] != "P" or not targets or len(set(targets)) != len(targets)):
                    raise ValueError(f"Exact target variants require a package case: {case['id']}")
            if not case["test_ids"] or len(set(case["test_ids"])) != len(case["test_ids"]):
                raise ValueError(f"Case has no concrete tests: {case['id']}")
            if any(identity.startswith("python::") for identity in case["test_ids"]) and features != ["independent"]:
                raise ValueError("Python tooling cannot stand in for a product feature build")
            if PRISM_TEST in case["test_ids"] and features != ["independent"]:
                raise ValueError("Consumer parser evidence is independent of product feature builds")
        missing = set(row["evidence_tiers"]) - {case["boundary"] for case in row["cases"]}
        if state == "complete" and missing:
            raise ValueError("Completed bindings omit declared evidence boundaries: "
                             + row["id"] + ": " + ", ".join(sorted(missing)))
    release_deferrals(document, "0.8.4-beta")
    return requirements, cases


def release_manual_scope(document, version):
    """Fixed, separately approved technical consumer scopes, not a rolling waiver."""
    managed = {"acceptance::prism::reference-instance", "acceptance::server::managed-console",
               "acceptance::server::managed-gui"}
    servers = {"acceptance::server::managed-console", "acceptance::server::managed-gui",
               "acceptance::server::bundled-console", "acceptance::server::bundled-gui"}
    consumers = servers | {"acceptance::prism::reference-instance", "acceptance::prism::bundled-instance",
                           "acceptance::consumer::modrinth-import", "acceptance::consumer::curseforge-import"}
    chosen = None
    for release, key, approved, selected in [("0.8.5-beta", "v085_manual_scope", "2026-11-11", managed),
                                             ("0.8.6-beta", "v086_manual_scope", "2026-11-15", managed),
                                             ("0.8.7-beta", "v087_manual_scope", "2026-11-15", managed),
                                             ("0.8.8-beta", "v088_manual_scope", "2026-11-19", servers),
                                             ("0.8.9-beta", "v089_manual_scope", "2026-12-06", consumers),
                                             ("0.8.10-beta", "v0810_manual_scope", "2026-12-07", consumers),
                                             ("0.8.10-beta.1", "v0810_hotfix_manual_scope", "2026-12-12", set()),
                                             ("0.8.10-beta.2", "v0810_hotfix_manual_scope", "2026-12-12", set()),
                                             ("0.8.10-beta.3", "v0810_hotfix_manual_scope", "2026-12-12", set()),
                                             ("0.8.10-beta.4", "v0810_hotfix_manual_scope", "2026-12-12", set()),
                                             ("0.8.10-beta.5", "v0810_hotfix_manual_scope", "2026-12-12", set()),
                                             ("0.8.10-beta.6", "v0810_hotfix_manual_scope", "2026-12-12", set()),
                                             ("0.8.11-beta.1", "v0811_manual_scope", "2026-12-13", set())]:
        scope = document.get("gates", {}).get(key)
        if scope is None:
            continue
        if (not isinstance(scope, dict)
                or set(scope) != {"approved_on", "reason", "platforms", "procedures"}
                or scope["approved_on"] != approved
                or scope["platforms"] != ([] if not selected else ["macos"])
                or not isinstance(scope["reason"], str) or not scope["reason"].strip()
                or not isinstance(scope["procedures"], list)
                or not all(isinstance(value, str) for value in scope["procedures"])
                or len(scope["procedures"]) != len(selected) or set(scope["procedures"]) != selected):
            raise ValueError(f"Invalid maintainer-approved v{release.removesuffix('-beta')} manual scope")
        operators = procedures()
        if any(identity not in operators or operators[identity]["boundary"] != "C" for identity in selected):
            raise ValueError("Manual scope must retain the selected consumer procedures")
        if version == release:
            chosen = scope
    return chosen


def release_deferrals(document, version):
    """Fixed release-specific operator scope; never substitute evidence.

    Only named operator procedures may be deferred. Native, package, parser,
    tooling and other automated obligations cannot be excluded through this field.
    Other release versions retain their full declared obligations. Separately
    approved release policies limit selected consumer variants to macOS without
    excluding automated obligations.
    """
    scope = document.get("gates", {}).get("v084_environment_deferrals")
    if scope is not None and (not isinstance(scope, dict) or set(scope) != {"approved_on", "reason", "cases"}
            or scope["approved_on"] != "2026-11-10" or not isinstance(scope["reason"], str)
            or not scope["reason"].strip() or not isinstance(scope["cases"], list)
            or not all(isinstance(case, str) for case in scope["cases"])
            or len(scope["cases"]) != len(set(scope["cases"]))):
        raise ValueError("Invalid maintainer-approved v0.8.4 environment scope")
    cases = {case["id"]: case for row in document["requirements"] for case in row["cases"]}
    operators = procedures()
    for identity in scope["cases"] if scope is not None else []:
        case = cases.get(identity)
        if (case is None or not case["test_ids"]
                or not all(test in operators for test in case["test_ids"])):
            raise ValueError("Environment deferral must name an existing operator-only case: " + identity)
    deferred = set(scope["cases"]) if scope is not None and version == "0.8.4-beta" else set()
    manual = release_manual_scope(document, version)
    if manual is not None:
        selected = set(manual["procedures"])
        for case in cases.values():
            # A mixed/automated case cannot be excluded by an operator policy.
            if case["test_ids"] and all(test in operators for test in case["test_ids"]):
                identities = set(case["test_ids"])
                if identities & selected and not identities <= selected:
                    raise ValueError("Selected and deferred manual procedures cannot share a case")
                if not identities & selected:
                    deferred.add(case["id"])
                elif not set(manual["platforms"]) <= set(case["required_platforms"]):
                    raise ValueError("Selected manual case lacks its required macOS variant: " + case["id"])
    return deferred


def release_variant_required(case, variant, deferred, manual):
    if case["id"] in deferred:
        return False
    if manual is not None and case["test_ids"] and all(test in manual["procedures"] for test in case["test_ids"]):
        return variant["platform"] in manual["platforms"]
    return True


def case_results(document, classification, evidence, revision, *, package_receipts=(), consumer_evidence=(), tooling_evidence=(), doctest_evidence=(), schema_evidence=(), acceptance_evidence=()):
    """Join already validated suite evidence; no test counts imply group coverage.

    The CI gate authenticates revision/cleanliness and re-reads inventory/JUnit
    before calling this function. This function is not an evidence-file loader.
    Missing cases, variants and incomplete decomposition remain NOT_RUN. Only the
    archive gate may supply package_receipts after binding archive/build/execution
    identities; ordinary suite receipts cannot assert their own package context.
    """
    validate_requirements(document)
    package_receipts = set(package_receipts)
    if not package_receipts <= {record["receipt_sha256"] for record in evidence}:
        raise ValueError("Package proof lacks its admitted suite receipt")
    bindings = {row["id"]: row for row in classification["tests"]}
    if {PRISM_TEST, SCHEMA_TEST} & bindings.keys():
        raise ValueError("Script observations cannot be classified as Rust tests")
    bindings[PRISM_TEST] = PRISM_BINDING
    bindings[SCHEMA_TEST] = SCHEMA_BINDING
    operator_bindings = procedures()
    for identity, definition in operator_bindings.items():
        if identity in bindings:
            raise ValueError("Operator acceptance identity conflicts with test classification")
        bindings[identity] = definition
    python_bindings = json.loads((ROOT / BINDINGS).read_text(encoding="utf-8"))["tests"]
    for binding in python_bindings:
        if binding["id"] in bindings or not binding["id"].startswith("python::"):
            raise ValueError("Python tooling identity conflicts with product classification")
        bindings[binding["id"]] = dict(binding, platforms=binding.get("platforms", list(PLATFORMS)))
    doctest_bindings = json.loads((ROOT / DOCTEST_BINDINGS).read_text(encoding="utf-8"))["tests"]
    for binding in doctest_bindings:
        if binding["id"] in bindings or not binding["id"].startswith("doctest::"):
            raise ValueError("Doctest identity conflicts with other classification")
        bindings[binding["id"]] = dict(binding, platforms=list(PLATFORMS))
    targets = classification["targets"]
    observed = {}
    receipts = {}
    for record in evidence:
        if record["source_revision"] != revision:
            raise ValueError("Acceptance evidence belongs to another revision")
        digest = record["receipt_sha256"]
        if digest in receipts and receipts[digest] != record:
            raise ValueError(f"Conflicting receipt evidence: {digest}")
        receipts[digest] = record
        seen_tests = set()
        platform = targets[record["target"]]
        features = record["features"]
        if features not in {"default", "telemetry"}:
            raise ValueError("Unknown acceptance product feature variant")
        graph = record["test_features"]
        if graph not in {"minimal", "all"}:
            raise ValueError("Unknown acceptance test feature graph")
        for test in record["tests"]:
            identity = test["id"]
            run_key = (identity, test.get("suite", ""))
            if run_key in seen_tests:
                raise ValueError(f"Duplicate test in receipt: {identity}")
            seen_tests.add(run_key)
            if (identity not in bindings or platform not in bindings[identity]["platforms"]
                    or graph not in bindings[identity].get("test_features", [])):
                raise ValueError(f"Acceptance evidence has an unclassified test variant: {identity}")
            if test["status"] not in {"PASS", "FAIL", "BLOCKED", "NOT_RUN"}:
                raise ValueError(f"Unexpected acceptance test status: {identity}")
            key = (identity, platform, features)
            outcome = {"status": test["status"], "artifact_sha256": record["artifact_sha256"],
                       "test_features": graph, "receipt_sha256": digest, "target": record["target"]}
            if "created_at" in record:
                outcome["created_at"] = record["created_at"]
            if "suite" in test:
                outcome["suite"] = test["suite"]
            observed.setdefault(key, {})[(digest, test.get("suite", ""))] = outcome

    for record in acceptance_evidence:
        identity = record["test_id"]
        if (record["source_revision"] != revision or record["kind"] != "operator-acceptance"
                or identity not in operator_bindings
                or record["boundary"] != bindings[identity]["boundary"]
                or record["platform"] not in bindings[identity]["platforms"]
                or targets.get(record["target"]) != record["platform"]
                or record["features"] not in {"default", "telemetry"}
                or record["status"] not in {"PASS", "FAIL", "BLOCKED", "NOT_RUN"}):
            raise ValueError("Unrelated operator acceptance observation")
        digest = record["receipt_sha256"]
        if digest in receipts and receipts[digest] != record:
            raise ValueError("Conflicting operator acceptance receipt")
        receipts[digest] = record
        outcome = {key: record[key] for key in ("status", "artifact_sha256", "receipt_sha256", "created_at", "target")}
        outcome.update(test_features="independent", producer="operator-acceptance",
                       operator=record["operator"], environment=record["environment"],
                       evidence_scope=record["evidence_scope"], procedures_sha256=record["procedures_sha256"])
        observed.setdefault((identity, record["platform"], record["features"]), {})[(digest, "operator-acceptance")] = outcome

    for record in schema_evidence:
        if (record["source_revision"] != revision or record["kind"] != "authoring-schema"
                or record["test_id"] != SCHEMA_TEST or record["features"] != "default"
                or targets.get(record["target"]) != record["platform"]
                or record["status"] not in {"PASS", "FAIL"}):
            raise ValueError("Unrelated authoring-schema observation")
        digest = record["receipt_sha256"]
        if digest in receipts and receipts[digest] != record:
            raise ValueError("Conflicting schema receipt evidence")
        receipts[digest] = record
        outcome = {key: record[key] for key in ("status", "artifact_sha256", "receipt_sha256", "created_at", "target")}
        outcome.update(test_features="independent", producer="authoring-schema",
                       observations_sha256=record["observations_sha256"])
        observed.setdefault((SCHEMA_TEST, record["platform"], "default"), {})[(digest, "authoring-schema")] = outcome

    for record in consumer_evidence:
        if (record["source_revision"] != revision or record["kind"] != "prism-parser"
                or record["test_id"] != PRISM_TEST or record["features"] != "independent"
                or record["platform"] not in PRISM_BINDING["platforms"]
                or record["status"] not in {"PASS", "FAIL"}):
            raise ValueError("Unrelated consumer parser observation")
        digest = record["receipt_sha256"]
        if digest in receipts and receipts[digest] != record:
            raise ValueError(f"Conflicting receipt evidence: {digest}")
        receipts[digest] = record
        outcome = {key: record[key] for key in ("status", "probe_sha256", "receipt_sha256", "created_at")}
        outcome.update(test_features="independent", producer="prism-parser",
                       prism_commit=record["prism_commit"], qt_version=record["qt_version"])
        observed.setdefault((PRISM_TEST, record["platform"], "independent"), {})[(digest, "prism-parser")] = outcome

    for record in tooling_evidence:
        if (record["source_revision"] != revision or record["kind"] != "python"
                or record["features"] != "independent" or record["platform"] not in PLATFORMS):
            raise ValueError("Unrelated Python tooling observation")
        digest = record["receipt_sha256"]
        if digest in receipts and receipts[digest] != record:
            raise ValueError("Conflicting Python receipt evidence")
        receipts[digest] = record
        seen = set()
        for test in record["tests"]:
            identity = test["id"]
            if (identity in seen or identity not in bindings or not identity.startswith("python::")
                    or test["status"] not in {"PASS", "FAIL", "NOT_RUN"}):
                raise ValueError("Unclassified or duplicate Python test observation")
            seen.add(identity)
            outcome = dict(status=test["status"], receipt_sha256=digest,
                           created_at=record["created_at"], test_features="independent", producer="python",
                           python_version=record["python_version"], interpreter_sha256=record["interpreter_sha256"])
            observed.setdefault((identity, record["platform"], "independent"), {})[(digest, "python")] = outcome

    for record in doctest_evidence:
        if (record["source_revision"] != revision or record["kind"] != "doctest"
                or record["platform"] != DOCTEST_TARGETS.get(record["target"])
                or record["test_features"] not in {"minimal", "all"}
                or record["status"] not in {"PASS", "FAIL", "NOT_RUN"}):
            raise ValueError("Unrelated rustdoc observation")
        digest = record["receipt_sha256"]
        if digest in receipts and receipts[digest] != record:
            raise ValueError("Conflicting rustdoc receipt evidence")
        receipts[digest] = record
        seen = set()
        for test in record["tests"]:
            identity = test["id"]
            if (identity in seen or identity not in bindings or not identity.startswith("doctest::")
                    or test["mode"] != bindings[identity]["mode"]
                    or test["status"] not in {"PASS", "FAIL", "NOT_RUN"}):
                raise ValueError("Unclassified, duplicate or wrong-mode rustdoc observation")
            seen.add(identity)
        # A failed run (including unparsed compiler diagnostics) cannot supply
        # passing fragments to cases, nor vanish when a later attempt passes.
        by_id = {test["id"]: test for test in record["tests"]}
        for binding in doctest_bindings:
            identity = binding["id"]
            test = by_id.get(identity)
            status = "FAIL" if record["status"] == "FAIL" else test["status"] if test else "NOT_RUN"
            outcome = dict(status=status, receipt_sha256=digest, created_at=record["created_at"],
                           test_features=record["test_features"], producer="rustdoc", mode=binding["mode"],
                           target=record["target"], rustdoc=record["rustdoc"], run_status=record["status"],
                           source_snapshot_sha256=record["source_snapshot_sha256"])
            observed.setdefault((identity, record["platform"], "independent"), {})[(digest, "rustdoc")] = outcome

    def test_result(identity, platform, features, target, packaged, graph=None):
        entries = {key: value for key, value in observed.get((identity, platform, features), {}).items()
                   if (not target or value["target"] == target)
                   and (not packaged or key[0] in package_receipts)
                   and (graph is None or value["test_features"] == graph)}
        attempts = [entries[key] for key in sorted(entries)]
        result = {"id": identity, "status": aggregate_outcomes(a["status"] for a in attempts),
                  "receipts": sorted({key[0] for key in entries}), "attempts": attempts}
        # Retain the compact representation only when every attempt agrees on
        # product identity and graph. Reports must not select an arbitrary winner.
        for field in ("artifact_sha256", "probe_sha256", "test_features"):
            values = {a[field] for a in attempts if field in a}
            if len(values) == 1:
                result[field] = values.pop()
        return result

    requirements = []
    for row in document["requirements"]:
        cases = []
        for case in row["cases"]:
            for identity in case["test_ids"]:
                binding = bindings.get(identity)
                if binding is None or not (binding["boundary"] == case["boundary"]
                        or case["boundary"] == "P" and binding["boundary"] in {"X", "I"}):
                    raise ValueError(f"Acceptance case lacks its required test boundary: {case['id']} / {identity}")
                if identity.startswith("doctest::") and case["doctest_mode"] != binding["mode"]:
                    raise ValueError(f"Case requires a different rustdoc execution mode: {case['id']}")
                if not set(case["required_platforms"]) <= set(binding["platforms"]):
                    raise ValueError(f"Acceptance case requires an unclassified platform: {case['id']}")
            variants = []
            exact_targets = case.get("required_targets", [])
            if exact_targets and (not set(exact_targets) <= targets.keys()
                                  or {targets[t] for t in exact_targets} != set(case["required_platforms"])):
                raise ValueError(f"Package targets disagree with required platforms: {case['id']}")
            hosts = [(targets[t], t) for t in exact_targets] if exact_targets else [
                (platform, None) for platform in case["required_platforms"]]
            for platform, target in hosts:
                for features in case["required_product_features"]:
                    for graph in case.get("required_test_features", [None]):
                        tests = [test_result(identity, platform, features, target, case["boundary"] == "P", graph)
                                 for identity in case["test_ids"]]
                        variant = {"platform": platform, "features": features, "tests": tests,
                                   "status": aggregate_outcomes(test["status"] for test in tests)}
                        if target:
                            variant["target"] = target
                        if graph is not None:
                            variant.update(test_features=graph, doctest_mode=case["doctest_mode"])
                        variants.append(variant)
            cases.append({"id": case["id"], "boundary": case["boundary"], "variants": variants,
                          "status": aggregate_outcomes([variant["status"] for variant in variants])})
        states = [case["status"] for case in cases]
        if row["case_bindings_status"] != "complete":
            states.append("NOT_RUN")
        requirements.append({"id": row["id"], "title": row.get("title", row["id"]), "scope": row["scope"], "risk": row["risk"],
                             "case_bindings_status": row["case_bindings_status"],
                             "status": aggregate_outcomes(states), "cases": cases})
    return {"source_revision": revision, "qualification": False, "requirements": requirements}

