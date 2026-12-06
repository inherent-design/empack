"""Root metadata projections; native bytes, locks and durability remain separate gates."""
import json
import os
from pathlib import Path

FIELDS = {"id", "saved", "identity", "expectedIdentity", "outside", "unknown", "owned", "ready", "expected"}


def cases(path):
    value = json.loads(Path(path).read_text(encoding="utf-8"))
    if (not isinstance(value, dict) or set(value) != {"schema", "cases"}
            or type(value["schema"]) is not int or value["schema"] != 1
            or not isinstance(value["cases"], list) or not 0 < len(value["cases"]) <= 64):
        raise ValueError("Unsupported association fixtures")
    seen = set()
    for row in value["cases"]:
        if (not isinstance(row, dict) or set(row) != FIELDS
                or not isinstance(row["id"], str) or not row["id"] or row["id"] in seen
                or not isinstance(row["saved"], str) or row["saved"] not in {"absent", "invalid", "valid"}
                or any(type(row[k]) is not int or not 0 <= row[k] <= 65535 for k in ("identity", "expectedIdentity"))
                or any(type(row[k]) is not bool for k in ("unknown", "owned", "ready"))
                or not isinstance(row["outside"], list) or len(row["outside"]) > 128
                or any(type(n) is not int or not 0 <= n <= 65535 for n in row["outside"])
                or not isinstance(row["expected"], list) or len(row["expected"]) != 4
                or any(type(v) is not bool for v in row["expected"])):
            raise ValueError("Invalid association fixture")
        seen.add(row["id"])
    return value["cases"]


def compare(output, rows):
    actual = json.loads(output)
    if (not isinstance(actual, list) or len(actual) != len(rows)
            or any(not isinstance(row, list) or len(row) != 4
                   or any(type(v) is not bool for v in row) for row in actual)
            or actual != [row["expected"] for row in rows]):
        raise ValueError("Association outcomes disagree with authored fixtures")
    return actual


def check(root, attempt, tools, worker, checked, sha256):
    rows = cases(root / "spec/publication/association-cases.json")
    # The caller has checked and compiled the owning publication contract.
    boolean = lambda v: "True{}" if v else "False{}"
    bit = lambda v: f'Bool.pick(String,{v},"true","false")'
    calls = []
    for row in rows:
        saved = {"absent": "P.NoAssociation{}", "invalid": "P.InvalidAssociation{}",
                 "valid": f'P.ValidAssociation{{{row["identity"]}n}}'}[row["saved"]]
        suffix = f'{row["expectedIdentity"]}n,{boolean(row["unknown"])},{boolean(row["owned"])},{boolean(row["ready"])}'
        after = f'P.initialize_association({saved},{suffix})'
        known = f'P.association_known({after},{row["expectedIdentity"]}n)'
        fields = [f'P.association_admitted({saved},{suffix})',
                  f'Bool.and(P.association_absent({saved}),{known})',known,
                  f'P.same_association({after},{saved})']
        calls.append('"[" ++ ' + ' ++ "," ++ '.join(bit(v) for v in fields) + ' ++ "]"')
    contract = os.path.relpath(root / "spec/publication/Contract.bend", attempt).replace(os.sep, "/")
    driver = attempt / "association.bend"
    driver.write_text(f'import Base\nimport {contract} as P\ndef main() -> IO(Unit):\n'
                      ' IO.write("[" ++ ' + ' ++ "," ++ '.join(calls) + ' ++ "]")\n')
    outputs = {}
    for name, command in (
        ("lean", [tools["lean"]["path"], "--run", "spec/publication/AssociationCases.lean", "spec/publication/association-cases.json"]),
        ("bend", [tools["bend"]["path"], str(driver)]),
    ):
        outputs[name] = compare(checked(command, attempt, f"association-{name}-cases", worker), rows)
    for field in range(4):
        changed = [row[:] for row in outputs["lean"]]
        changed[0][field] = not changed[0][field]
        try:
            compare(json.dumps(changed), rows)
        except ValueError:
            continue
        raise ValueError("Changed association outcome was admitted")
    return {"cases": [row["id"] for row in rows], "outcomes": outputs,
            "changed_fields_rejected": 4, "driver_sha256": sha256(driver)}
