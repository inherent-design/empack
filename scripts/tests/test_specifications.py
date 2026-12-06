"""Protect formal-result admission against missing, mistyped, and changed data."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from verification.specifications import cases, compare
from verification import publication_specification as publication
from verification import storage_budget_specification as budget


class SpecificationEvidence(unittest.TestCase):
    def test_storage_budget_evidence_requires_complete_typed_cases_and_exact_results(self):
        source = Path(__file__).resolve().parents[2] / "spec/publication/budget-cases.json"
        rows = budget.cases(source)
        measured = [row["expected"] for row in rows]
        self.assertEqual(budget.compare(json.dumps(measured), rows), measured)
        for field in range(4):
            changed = copy.deepcopy(measured)
            changed[0][field] = not changed[0][field]
            with self.subTest(field=field), self.assertRaises(ValueError):
                budget.compare(json.dumps(changed), rows)
        for invalid in ([], measured[:-1], [[int(v) for v in row] for row in measured], "PASS"):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                budget.compare(json.dumps(invalid), rows)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "cases.json"
            for key, value in (("active", 1), ("actual", True), ("workers", -1),
                               ("peak", 65536), ("expected", [True]), ("extra", 0)):
                data = json.loads(source.read_text())
                data["cases"][0][key] = value
                path.write_text(json.dumps(data))
                with self.subTest(key=key), self.assertRaises(ValueError):
                    budget.cases(path)
    def test_publication_policy_and_accounting_fields_cannot_be_dropped_or_relabelled(self):
        source = Path(__file__).resolve().parents[2] / "spec/publication/cases.json"
        rows = publication.cases(source)
        measured = [row["expected"] for row in rows]
        self.assertEqual(publication.compare(json.dumps(measured), rows), measured)
        for field in range(6):
            changed = copy.deepcopy(measured)
            changed[0][field] = not changed[0][field]
            with self.subTest(field=field), self.assertRaises(ValueError):
                publication.compare(json.dumps(changed), rows)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "cases.json"
            for key, value in (("phase", "unknown"), ("phase", []),
                               ("position", "unknown"), ("position", {}),
                               ("complete", 1), ("request", -1), ("request", 65536),
                               ("request", True), ("expected", [True]), ("unexpected", False)):
                data = json.loads(source.read_text())
                data["cases"][0][key] = value
                path.write_text(json.dumps(data))
                with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                    publication.cases(path)

    def test_unknown_fixtures_and_changed_or_missing_outcomes_fail_admission(self):
        source = Path(__file__).resolve().parents[2] / "spec/subscription/cases.json"
        rows = cases(source)
        measured = [[row["incoming"], row["saved"]] for row in rows]
        self.assertEqual(compare(json.dumps(measured), rows), measured)
        changed = copy.deepcopy(measured)
        changed[0][1] = not changed[0][1]
        for invalid in ([], measured[:-1], measured + [measured[0]], changed,
                        [[int(v) for v in pair] for pair in measured], {}, "PASS"):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                compare(json.dumps(invalid), rows)
        original = json.loads(source.read_text())
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "cases.json"
            for mutation in ("schema", "empty", "duplicate", "field", "type", "floor", "keys"):
                data = copy.deepcopy(original)
                if mutation == "schema":
                    data["schema"] = 2
                elif mutation == "empty":
                    data["cases"] = []
                elif mutation == "duplicate":
                    data["cases"].append(data["cases"][0])
                elif mutation == "field":
                    data["cases"][0]["unqualified"] = True
                elif mutation == "type":
                    data["cases"][0]["saved"] = 1
                else:
                    data["cases"][0][mutation] = "unknown"
                path.write_text(json.dumps(data))
                with self.subTest(mutation=mutation), self.assertRaises(ValueError):
                    cases(path)
