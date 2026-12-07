"""Check maintained subscription contracts; no product or native qualification."""
import json
import os
from pathlib import Path
import shutil


def cases(path):
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    if (not isinstance(data, dict) or set(data) != {"schema", "cases"}
            or type(data["schema"]) is not int or data["schema"] != 1
            or not isinstance(data["cases"], list) or not 0 < len(data["cases"]) <= 32):
        raise ValueError("Unsupported or empty subscription specification fixtures")
    seen = set()
    for row in data["cases"]:
        if not isinstance(row, dict) or set(row) != {"id", "floor", "keys", "observed", "compatible", "incoming", "saved"}:
            raise ValueError("Unknown subscription fixture field")
        if not isinstance(row["id"], str) or not row["id"] or row["id"] in seen:
            raise ValueError("Nonempty unique subscription case identities required")
        seen.add(row["id"])
        if row["floor"] not in {"none", "exact", "older", "higher", "other-payload", "other-origin", "other-pack"}:
            raise ValueError("Unknown floor fixture")
        if row["keys"] not in {"trusted", "none", "other"}:
            raise ValueError("Unknown key fixture")
        if any(type(row[key]) is not bool for key in ("observed", "compatible", "incoming", "saved")):
            raise ValueError("Boolean fixture fields required")
    return data["cases"]


def compare(output, rows):
    actual = json.loads(output)
    expected = [[row["incoming"], row["saved"]] for row in rows]
    if (not isinstance(actual, list) or len(actual) != len(expected)
            or any(not isinstance(pair, list) or len(pair) != 2
                   or any(type(value) is not bool for value in pair) for pair in actual)
            or actual != expected):
        raise ValueError("Model outcomes disagree with authored subscription cases")
    return actual


def bend_driver(root, attempt, rows):
    contract = os.path.relpath(root / "spec/subscription/Contract.bend", attempt).replace(os.sep, "/")
    floors = {
        "none": "None{}", "exact": "Some{S.current()}",
        "older": "Some{S.Floor{S.Binding{1n,1n,1n},1n,1n}}",
        "higher": "Some{S.Floor{S.Binding{1n,1n,1n},3n,1n}}",
        "other-payload": "Some{S.Floor{S.Binding{1n,1n,1n},2n,2n}}",
        "other-origin": "Some{S.Floor{S.Binding{1n,2n,1n},2n,1n}}",
        "other-pack": "Some{S.Floor{S.Binding{2n,1n,1n},2n,1n}}",
    }
    calls = []
    boolean = lambda value: "True{}" if value else "False{}"
    for row in rows:
        auth, compat, observed = map(boolean, (row["keys"] == "trusted", row["compatible"], row["observed"]))
        floor = floors[row["floor"]]
        calls.append(f'"[" ++ S.bits(S.incoming({auth},{compat},S.current(),{floor}),'
                     f'S.saved({auth},{compat},{observed},S.current(),{floor})) ++ "]"')
    path = attempt / "cases.bend"
    path.write_text(f'import Base\nimport {contract} as S\n\ndef main() -> IO(Unit):\n'
                    ' IO.write("[" ++ ' + ' ++ "," ++ '.join(calls) + ' ++ "]")\n', encoding="utf-8")
    return path


def check(root, attempt, environment, checked, sha256):
    rows = cases(root / "spec/subscription/cases.json")
    pin = json.loads((root / "spec/toolchain.json").read_text())
    tools = {}
    for name in ("lean", "bend"):
        value = environment.get(name.upper(), name)
        path = shutil.which(value)
        if not path:
            raise ValueError(f"Required {name} unavailable; run scripts/setup-spec-tools.py and set LEAN/BEND")
        tools[name] = {"path": str(Path(path).resolve()), "sha256": sha256(path)}
    version = checked([tools["lean"]["path"], "--version"], attempt, "lean-version", environment)
    if not version.startswith(f'Lean (version {pin["lean"]["version"]},'):
        raise ValueError("Lean does not match spec/toolchain.json")
    bend_version = checked([tools["bend"]["path"], "--help"], attempt, "bend-version", environment)
    if not bend_version.startswith(f'Bend {pin["bend"]}:'):
        raise ValueError("Bend does not match spec/toolchain.json")
    # Bend's proven kernel invokes `lean` itself. Bind that child lookup to the
    # same admitted Lean executable, even when LEAN is absolute and PATH lacks it
    # or names another installation. Do not change the caller's environment.
    worker = dict(environment, LEAN_PATH=str(attempt),
                  PATH=str(Path(tools["lean"]["path"]).parent) + os.pathsep
                  + environment.get("PATH", os.defpath))
    child_lean = shutil.which("lean", path=worker["PATH"])
    if not child_lean or Path(child_lean).resolve() != Path(tools["lean"]["path"]):
        raise ValueError("Bend kernel must resolve the admitted Lean executable on its child PATH")
    module = attempt / "spec/subscription/Contract.olean"
    module.parent.mkdir(parents=True)
    checked([tools["lean"]["path"], "-DwarningAsError=true", "-o", str(module),
             "spec/subscription/Contract.lean"], attempt, "lean-laws", worker)
    verdict = checked([tools["bend"]["path"], "spec/subscription/Contract.bend", "--verdict"],
                      attempt, "bend-laws", worker)
    if verdict.strip() != "ALL PROOFS CHECK":
        raise ValueError("Bend proof verdict unavailable or incomplete")
    outputs = {}
    outputs["lean"] = checked([tools["lean"]["path"], "--run", "spec/subscription/Cases.lean",
                               "spec/subscription/cases.json"], attempt, "lean-cases", worker)
    driver = bend_driver(root, attempt, rows)
    outputs["bend"] = checked([tools["bend"]["path"], str(driver)], attempt, "bend-cases", worker)
    outcomes = {name: compare(output, rows) for name, output in outputs.items()}
    # An intentionally changed measured field must fail the same admission path.
    changed = json.loads(outputs["lean"])
    changed[0][1] = not changed[0][1]
    try:
        compare(json.dumps(changed), rows)
    except ValueError:
        pass
    else:
        raise ValueError("Changed-outcome control was incorrectly admitted")
    migration = json.loads((root / "spec/migration/cases.json").read_text())
    if (not isinstance(migration, dict) or set(migration) != {"schema", "cases"}
            or type(migration["schema"]) is not int or migration["schema"] != 1
            or not isinstance(migration["cases"], list) or len(migration["cases"]) != 4):
        raise ValueError("Unsupported migration fixture schema")
    seen = set()
    calls = []
    expected = []
    for row in migration["cases"]:
        if (not isinstance(row, dict) or set(row) != {"id", "json", "preview", "allowed"} or not isinstance(row["id"], str)
                or not row["id"] or row["id"] in seen
                or any(type(row[k]) is not bool for k in ("json", "preview", "allowed"))):
            raise ValueError("Invalid migration fixture")
        seen.add(row["id"])
        boolean = lambda value: "True{}" if value else "False{}"
        calls.append(f'Bool.pick(String,M.allowed({boolean(row["json"])},{boolean(row["preview"])}),"true","false")')
        expected.append(row["allowed"])
    module = attempt / "spec/migration/Contract.olean"
    module.parent.mkdir(parents=True)
    checked([tools["lean"]["path"], "-DwarningAsError=true", "-o", str(module),
             "spec/migration/Contract.lean"], attempt, "migration-lean-laws", worker)
    verdict = checked([tools["bend"]["path"], "spec/migration/Contract.bend", "--verdict"],
                      attempt, "migration-bend-laws", worker)
    if verdict.strip() != "ALL PROOFS CHECK":
        raise ValueError("Migration Bend proof verdict incomplete")
    driver = attempt / "migration.bend"
    contract = os.path.relpath(root / "spec/migration/Contract.bend", attempt).replace(os.sep, "/")
    driver.write_text(f'import Base\nimport {contract} as M\ndef main() -> IO(Unit):\n'
                      ' IO.write("[" ++ ' + ' ++ "," ++ '.join(calls) + ' ++ "]")\n')
    migration_outcomes = {}
    for name, command in (
        ("lean", [tools["lean"]["path"], "--run", "spec/migration/Cases.lean", "spec/migration/cases.json"]),
        ("bend", [tools["bend"]["path"], str(driver)]),
    ):
        actual = json.loads(checked(command, attempt, f"migration-{name}-cases", worker))
        if (not isinstance(actual, list) or any(type(value) is not bool for value in actual)
                or actual != expected):
            raise ValueError("Migration model outcomes disagree with authored cases")
        migration_outcomes[name] = actual
    from verification.publication_specification import check as publication_check
    publication = publication_check(root, attempt, tools, worker, checked, sha256)
    from verification.dependency_specification import check as dependency_check
    dependencies = dependency_check(root, attempt, tools, worker, checked, sha256)
    module = attempt / "spec/operations/Contract.olean"
    module.parent.mkdir(parents=True)
    checked([tools["lean"]["path"], "-DwarningAsError=true", "-o", str(module),
             "spec/operations/Contract.lean"], attempt, "operations-lean-laws", worker)
    verdict = checked([tools["bend"]["path"], "spec/operations/Contract.bend", "--verdict"],
                      attempt, "operations-bend-laws", worker)
    if verdict.strip() != "ALL PROOFS CHECK":
        raise ValueError("Operation observation Bend verdict incomplete")
    return {"tools": tools, "lean_version": version.strip(), "bend_version": bend_version.splitlines()[0],
            "cases": [r["id"] for r in rows],
            "outcomes": outcomes, "changed_outcome_control": "rejected",
            "migration_outcomes": migration_outcomes,
            "publication": publication,
            "dependencies": dependencies,
            "operations": {"lean_laws": 18, "bend_laws": 11,
                           "scope": "Provisional observations, terminal absorption, independent driver/all-worker-fault conservation and compatible headline priority; native retirement is a separate premise"},
            "driver_sha256": {p.name: sha256(p) for p in (attempt / "cases.bend", driver)}}
