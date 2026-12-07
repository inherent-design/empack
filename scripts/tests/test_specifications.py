"""Protect formal-result admission against missing, mistyped, and changed data."""
import copy
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from verification.specifications import cases, compare
from verification import specifications
from verification import publication_specification as publication
from verification import storage_budget_specification as budget
from verification import dependency_specification as dependency
from verification import association_specification as association


class SpecificationEvidence(unittest.TestCase):
    def test_bend_kernel_resolves_the_admitted_lean_without_ambient_toolchain(self):
        root = Path(__file__).resolve().parents[2]
        pin = json.loads((root / "spec/toolchain.json").read_text())
        original_path = os.environ.get("PATH")
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            suffix = ".exe" if os.name == "nt" else ""
            lean = work / "selected" / ("lean" + suffix)
            bend = work / "bend" / ("bend" + suffix)
            ambient = work / "ambient" / ("lean" + suffix)
            for path in (lean, bend, ambient):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"tool identity fixture")
                path.chmod(0o755)
            environment = {"LEAN": str(lean), "BEND": str(bend),
                           "PATH": str(ambient.parent)}
            attempt = work / "attempt"
            attempt.mkdir()

            class ObservedKernelEnvironment(Exception):
                pass

            def checked(command, at, label, child_environment):
                if label == "lean-version":
                    return f'Lean (version {pin["lean"]["version"]}, fixture)'
                if label == "bend-version":
                    return f'Bend {pin["bend"]}: fixture'
                if label == "bend-laws":
                    resolved = specifications.shutil.which(
                        "lean", path=child_environment["PATH"])
                    self.assertIsNotNone(resolved)
                    self.assertEqual(Path(resolved).resolve(), lean.resolve())
                    self.assertEqual(child_environment["LEAN_PATH"], str(attempt))
                    self.assertIn(str(ambient.parent),
                                  child_environment["PATH"].split(os.pathsep))
                    raise ObservedKernelEnvironment
                self.assertEqual(label, "lean-laws")
                return ""

            with self.assertRaises(ObservedKernelEnvironment):
                specifications.check(root, attempt, environment, checked, lambda _: "fixture")
            renamed = lean.with_name("renamed-lean" + suffix)
            lean.rename(renamed)
            environment["LEAN"] = str(renamed)
            with self.assertRaisesRegex(ValueError, "Bend kernel must resolve the admitted Lean"):
                specifications.check(root, attempt, environment, checked, lambda _: "fixture")
        self.assertEqual(os.environ.get("PATH"), original_path)

    def test_association_fixtures_keep_canonical_and_scratch_roles_separate(self):
        source = Path(__file__).resolve().parents[2] / "spec/publication/association-cases.json"
        rows = association.cases(source)
        measured = [row["expected"] for row in rows]
        self.assertEqual(association.compare(json.dumps(measured), rows), measured)
        for field in range(4):
            changed = copy.deepcopy(measured)
            changed[0][field] = not changed[0][field]
            with self.subTest(field=field), self.assertRaises(ValueError):
                association.compare(json.dumps(changed), rows)
        for mutate in [
            lambda r: r[0].update(saved="scratch-is-authority"),
            lambda r: r[0].update(owned=1),
            lambda r: r[0].update(outside=[False]),
            lambda r: r[0].update(expectedIdentity=True),
            lambda r: r[0].update(extra="implicit adoption"),
            lambda r: r.append(copy.deepcopy(r[0])),
        ]:
            changed = copy.deepcopy(rows)
            mutate(changed)
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "cases.json"
                path.write_text(json.dumps({"schema": 1, "cases": changed}))
                with self.assertRaises(ValueError):
                    association.cases(path)

    def test_dependency_admission_requires_exact_typed_inputs_and_all_outcome_fields(self):
        source = Path(__file__).resolve().parents[2] / "spec/dependencies/cases.json"
        rows = dependency.cases(source)
        observed = [row["expected"] for row in rows]
        self.assertEqual(dependency.compare(json.dumps(observed), rows), observed)
        for field in range(5):
            changed = copy.deepcopy(observed)
            changed[0][field] = not changed[0][field]
            with self.subTest(field=field), self.assertRaises(ValueError):
                dependency.compare(json.dumps(changed), rows)
        for mutate in [
            lambda r: r[0].update(extra=True),
            lambda r: r[0].update(key=True),
            lambda r: r[0].update(roots=[False]),
            lambda r: r[0].update(roots=[1, 1]),
            lambda r: r[0].update(proposed=1),
            lambda r: r[0].update(changes=["arbitrary-native-path"]),
            lambda r: r[0].update(expected=[1, True, True, False, False]),
            lambda r: r.append(copy.deepcopy(r[0])),
        ]:
            changed = copy.deepcopy(rows)
            mutate(changed)
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "cases.json"
                path.write_text(json.dumps({"schema": 1, "cases": changed}))
                with self.assertRaises(ValueError):
                    dependency.cases(path)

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
