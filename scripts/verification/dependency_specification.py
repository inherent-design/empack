"""Dependency admission projections; complete-lock/native witnesses remain Rust gates."""
import json
import os
from pathlib import Path

FIELDS = {"id", "roots", "key", "retained", "original", "proposed", "fresh", "grant",
          "changes", "required", "unknown", "ack", "expected"}
TARGETS = {"intent": "Intent", "bindings": "Bindings", "lock": "Lock",
           "installed": "Installed", "other": "Other"}


def cases(path):
    value = json.loads(Path(path).read_text(encoding="utf-8"))
    if (not isinstance(value, dict) or set(value) != {"schema", "cases"}
            or type(value["schema"]) is not int or value["schema"] != 1
            or not isinstance(value["cases"], list) or not 0 < len(value["cases"]) <= 64):
        raise ValueError("Unsupported dependency cases")
    seen = set()
    for row in value["cases"]:
        if (not isinstance(row, dict) or set(row) != FIELDS
                or not isinstance(row["id"], str) or not row["id"] or row["id"] in seen
                or type(row["key"]) is not int or not 0 <= row["key"] <= 65535
                or any(type(row[k]) is not bool for k in ("retained", "fresh", "grant", "ack"))
                or any(not isinstance(row[k], str) or not 0 < len(row[k]) <= 1024
                       for k in ("original", "proposed"))
                or any(not isinstance(row[k], list) or len(row[k]) > 128
                       or any(type(n) is not int or not 0 <= n <= 65535 for n in row[k])
                       or len(set(row[k])) != len(row[k]) for k in ("roots", "required", "unknown"))
                or not isinstance(row["changes"], list) or len(row["changes"]) > 128
                or any(not isinstance(v, str) or v not in TARGETS for v in row["changes"])
                or not isinstance(row["expected"], list) or len(row["expected"]) != 5
                or any(type(b) is not bool for b in row["expected"])):
            raise ValueError("Invalid dependency case")
        seen.add(row["id"])
    return value["cases"]


def compare(output, rows):
    actual = json.loads(output)
    if (not isinstance(actual, list) or len(actual) != len(rows)
            or any(not isinstance(row, list) or len(row) != 5
                   or any(type(v) is not bool for v in row) for row in actual)
            or actual != [row["expected"] for row in rows]):
        raise ValueError("Dependency outcomes disagree with authored cases")
    return actual


def check(root, attempt, tools, worker, checked, sha256):
    rows = cases(root / "spec/dependencies/cases.json")
    module = attempt / "spec/dependencies/Contract.olean"
    module.parent.mkdir(parents=True)
    checked([tools["lean"]["path"], "-DwarningAsError=true", "-o", str(module),
             "spec/dependencies/Contract.lean"], attempt, "dependency-lean-laws", worker)
    verdict = checked([tools["bend"]["path"], "spec/dependencies/Contract.bend", "--verdict"],
                      attempt, "dependency-bend-laws", worker)
    if verdict.strip() != "ALL PROOFS CHECK":
        raise ValueError("Dependency Bend proof verdict incomplete")
    # A bijection assigns opaque full-record strings to atoms for Bend's equality
    # projection. Neither this mapping nor model agreement authenticates native data.
    records = {value: index for index, value in enumerate(sorted(
        {row[key] for row in rows for key in ("original", "proposed")}))}
    boolean = lambda v: "True{}" if v else "False{}"
    bit = lambda expr: f'Bool.pick(String,{expr},"true","false")'
    def roots(values):
        result = "Nil{}"
        for value in reversed(values):
            result = f"Con{{{value}n,{result}}}"
        return result
    calls = []
    for row in rows:
        changes = "Nil{}"
        for target in reversed(row["changes"]):
            key = f'{row["key"]}n' if target in {"installed", "other"} else ""
            changes = f"Con{{D.{TARGETS[target]}{{{key}}},{changes}}}"
        present = f'D.has({roots(row["roots"])},{row["key"]}n)'
        same = f'Nat.is_eq({records[row["original"]]}n,{records[row["proposed"]]}n)'
        allowed = (f'D.restore_allowed({present},{boolean(row["retained"])},{same},'
                   f'{boolean(row["fresh"])},{boolean(row["grant"])},D.documents_only({changes}))')
        refusal = (f'D.removal({boolean(bool(row["required"]))},'
                   f'{boolean(bool(row["unknown"]))},{boolean(row["ack"])})')
        fields = [allowed, f'Bool.or({present},{allowed})',
                  *(f'Nat.is_eq({refusal},{code}n)' for code in range(3))]
        calls.append('"[" ++ ' + ' ++ "," ++ '.join(bit(f) for f in fields) + ' ++ "]"')
    contract = os.path.relpath(root / "spec/dependencies/Contract.bend", attempt).replace(os.sep, "/")
    driver = attempt / "dependencies.bend"
    driver.write_text(f"import Base\nimport {contract} as D\ndef main() -> IO(Unit):\n"
                      ' IO.write("[" ++ ' + ' ++ "," ++ '.join(calls) + ' ++ "]")\n')
    outputs = {}
    for name, command in (
        ("lean", [tools["lean"]["path"], "--run", "spec/dependencies/Cases.lean", "spec/dependencies/cases.json"]),
        ("bend", [tools["bend"]["path"], str(driver)]),
    ):
        outputs[name] = compare(checked(command, attempt, f"dependency-{name}-cases", worker), rows)
    for field in range(5):
        changed = [row[:] for row in outputs["lean"]]
        changed[0][field] = not changed[0][field]
        try:
            compare(json.dumps(changed), rows)
        except ValueError:
            continue
        raise ValueError("Changed dependency outcome was admitted")
    return {"cases": [row["id"] for row in rows], "outcomes": outputs,
            "changed_fields_rejected": 5, "driver_sha256": sha256(driver)}
