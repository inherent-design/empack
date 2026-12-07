"""Bounded payload policy and ledger projections, not native retirement proof."""
import json
import os
from pathlib import Path


PHASES = {name: name.capitalize() for name in ("prepared", "entered", "restoring", "settled", "uncertain")}
POSITIONS = {name: name.capitalize() for name in ("original", "target", "other", "missing")}
BOOLEANS = {"complete", "beforePinned", "afterPinned"}
NUMBERS = {"stored", "reserved", "limit", "request", "consume"}
FIELDS = {"id", "phase", "position", "expected"} | BOOLEANS | NUMBERS


def cases(path):
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    if (not isinstance(data, dict) or set(data) != {"schema", "cases"}
            or type(data["schema"]) is not int or data["schema"] != 1
            or not isinstance(data["cases"], list) or not 0 < len(data["cases"]) <= 64):
        raise ValueError("Unsupported publication fixture schema")
    seen = set()
    for row in data["cases"]:
        if (not isinstance(row, dict) or set(row) != FIELDS
                or not isinstance(row["id"], str) or not row["id"] or row["id"] in seen
                or not isinstance(row["phase"], str) or row["phase"] not in PHASES
                or not isinstance(row["position"], str) or row["position"] not in POSITIONS
                or any(type(row[k]) is not bool for k in BOOLEANS)
                or any(type(row[k]) is not int or not 0 <= row[k] <= 65535 for k in NUMBERS)
                or not isinstance(row["expected"], list) or len(row["expected"]) != 6
                or any(type(v) is not bool for v in row["expected"])):
            raise ValueError("Invalid publication fixture")
        seen.add(row["id"])
    return data["cases"]


def compare(output, rows):
    result = json.loads(output)
    if (not isinstance(result, list) or len(result) != len(rows)
            or any(not isinstance(v, list) or len(v) != 6
                   or any(type(b) is not bool for b in v) for v in result)
            or result != [row["expected"] for row in rows]):
        raise ValueError("Publication outcomes disagree with authored cases")
    return result


def check(root, attempt, tools, worker, checked, sha256):
    rows = cases(root / "spec/publication/cases.json")
    module = attempt / "spec/publication/Contract.olean"
    module.parent.mkdir(parents=True)
    checked([tools["lean"]["path"], "-DwarningAsError=true", "-o", str(module),
             "spec/publication/Contract.lean"], attempt, "publication-lean-laws", worker)
    verdict = checked([tools["bend"]["path"], "spec/publication/Contract.bend", "--verdict"],
                      attempt, "publication-bend-laws", worker)
    if verdict.strip() != "ALL PROOFS CHECK":
        raise ValueError("Publication Bend proof verdict incomplete")
    calls = []
    boolean = lambda value: "True{}" if value else "False{}"
    bit = lambda value: f'Bool.pick(String,{value},"true","false")'
    for r in rows:
        phase, position = f'P.{PHASES[r["phase"]]}{{}}', f'P.{POSITIONS[r["position"]]}{{}}'
        after, before = f"P.needs_after({phase},{position})", f"P.needs_before({phase})"
        fields = [after, before,
                  f'P.eligible({boolean(r["complete"])},{after},{boolean(r["afterPinned"])})',
                  f'P.eligible({boolean(r["complete"])},{before},{boolean(r["beforePinned"])})',
                  f'P.reserve_allowed({r["stored"]}n,{r["reserved"]}n,{r["limit"]}n,{r["request"]}n)',
                  f'P.consume_allowed({r["reserved"]}n,{r["consume"]}n)']
        calls.append('"[" ++ ' + ' ++ "," ++ '.join(bit(f) for f in fields) + ' ++ "]"')
    contract = os.path.relpath(root / "spec/publication/Contract.bend", attempt).replace(os.sep, "/")
    driver = attempt / "publication.bend"
    driver.write_text(f'import Base\nimport {contract} as P\ndef main() -> IO(Unit):\n'
                      ' IO.write("[" ++ ' + ' ++ "," ++ '.join(calls) + ' ++ "]")\n')
    outcomes = {}
    for name, command in (
        ("lean", [tools["lean"]["path"], "--run", "spec/publication/Cases.lean", "spec/publication/cases.json"]),
        ("bend", [tools["bend"]["path"], str(driver)]),
    ):
        outcomes[name] = compare(checked(command, attempt, f"publication-{name}-cases", worker), rows)
    # Each reported policy/accounting field must independently affect admission.
    for i in range(6):
        changed = [row[:] for row in outcomes["lean"]]
        changed[0][i] = not changed[0][i]
        try:
            compare(json.dumps(changed), rows)
        except ValueError:
            continue
        raise ValueError("Changed publication field was admitted")
    from verification.storage_budget_specification import check as budget_check
    budget = budget_check(root, attempt, tools, worker, checked, sha256)
    from verification.association_specification import check as association_check
    association = association_check(root, attempt, tools, worker, checked, sha256)
    return {"cases": [r["id"] for r in rows], "outcomes": outcomes,
            "changed_fields_rejected": 6, "driver_sha256": sha256(driver), "budget": budget,
            "association": association}
