"""Authored reservation projections; native identities/worker closure stay Rust obligations."""
import json
import os
from pathlib import Path

NUMBERS = {"actual", "limit", "peak", "claimEpoch", "requestEpoch", "workers", "request", "write"}


def cases(path):
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    if (not isinstance(data, dict) or set(data) != {"schema", "cases"}
            or type(data["schema"]) is not int or data["schema"] != 1
            or not isinstance(data["cases"], list) or not 0 < len(data["cases"]) <= 64):
        raise ValueError("Unsupported storage budget fixture schema")
    seen = set()
    for row in data["cases"]:
        if (not isinstance(row, dict) or set(row) != NUMBERS | {"id", "active", "expected"}
                or not isinstance(row["id"], str) or not row["id"] or row["id"] in seen
                or type(row["active"]) is not bool
                or any(type(row[k]) is not int or not 0 <= row[k] <= 65535 for k in NUMBERS)
                or not isinstance(row["expected"], list) or len(row["expected"]) != 4
                or any(type(value) is not bool for value in row["expected"])):
            raise ValueError("Invalid storage budget fixture")
        seen.add(row["id"])
    return data["cases"]


def compare(output, rows):
    actual = json.loads(output)
    if (not isinstance(actual, list) or len(actual) != len(rows)
            or any(not isinstance(row, list) or len(row) != 4
                   or any(type(value) is not bool for value in row) for row in actual)
            or actual != [row["expected"] for row in rows]):
        raise ValueError("Storage budget outcomes disagree with authored cases")
    return actual


def check(root, attempt, tools, worker, checked, sha256):
    rows = cases(root / "spec/publication/budget-cases.json")
    contract = os.path.relpath(root / "spec/publication/Contract.bend", attempt).replace(os.sep, "/")
    calls = []
    bit = lambda expr: f'Bool.pick(String,{expr},"true","false")'
    for row in rows:
        owner = f'P.Claimed{{{row["claimEpoch"]}n,{row["workers"]}n}}' if row["active"] else 'P.Idle{}'
        fields = [f'Bool.and(P.admission_available({owner}),P.reserve_allowed({row["actual"]}n,0n,{row["limit"]}n,{row["request"]}n))',
                  f'P.release_allowed({owner},{row["requestEpoch"]}n)',
                  f'P.materialization_allowed({owner},{row["actual"]}n,{row["peak"]}n,{row["write"]}n)',
                  f'P.booked_within({owner},{row["actual"]}n,{row["peak"]}n,{row["limit"]}n)']
        calls.append('"[" ++ ' + ' ++ "," ++ '.join(bit(expr) for expr in fields) + ' ++ "]"')
    driver = attempt / "storage-budget.bend"
    driver.write_text(f'import Base\nimport {contract} as P\ndef main() -> IO(Unit):\n'
                      ' IO.write("[" ++ ' + ' ++ "," ++ '.join(calls) + ' ++ "]")\n')
    outputs = {}
    for name, command in (
        ("lean", [tools["lean"]["path"], "--run", "spec/publication/BudgetCases.lean", "spec/publication/budget-cases.json"]),
        ("bend", [tools["bend"]["path"], str(driver)]),
    ):
        outputs[name] = compare(checked(command, attempt, f"storage-budget-{name}-cases", worker), rows)
    for field in range(4):
        changed = [row[:] for row in outputs["lean"]]
        changed[0][field] = not changed[0][field]
        try:
            compare(json.dumps(changed), rows)
        except ValueError:
            continue
        raise ValueError("Changed storage budget outcome was admitted")
    return {"cases": [row["id"] for row in rows], "outcomes": outputs,
            "changed_fields_rejected": 4, "driver_sha256": sha256(driver)}
