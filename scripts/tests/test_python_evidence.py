"""Synthetic lifecycle records test admission; they are not product executions."""
import io
import json
from pathlib import Path
import sys
import tempfile
import tomllib
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from verification.evidence import sha256, write_json
from verification.python_tests import (BINDINGS, PRODUCER_INPUTS, ObservedResult, compare_inventory,
                                       inputs, inspect_python_evidence, outcomes, platform_outcomes)

REVISION = "a" * 40


def fixture(root, output, classification=None, target="x86_64-unknown-linux-gnu"):
    """Small synthetic evidence set; never executed or used as real qualification."""
    output.mkdir(parents=True, exist_ok=True)
    if classification is None:
        (root / BINDINGS).parent.mkdir(parents=True)
        classification = {"schema": 1, "tests": [{"id": "python::fixture.Case.test_pass", "boundary": "U"}]}
        (root / "scripts").mkdir()
        (root / "scripts/fixture.py").write_text("# synthetic source\n")
        for name in PRODUCER_INPUTS:
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("# synthetic producer identity; not executable evidence\n")
        (root / "rust-toolchain.toml").write_text('[toolchain]\nchannel = "1.99.1"\n')
        write_json(root / BINDINGS, classification)
        write_json(root / "tests/verification/requirements.json", {"synthetic": True})
    platform = "macos" if "-apple-darwin" in target else "windows" if "-windows-" in target else "linux"
    inventory = {"schema": 1, "source": "unittest-loader", "tests": [
        {"id": row["id"].removeprefix("python::"),
         "ignored": platform not in row.get("platforms", ["linux", "macos", "windows"])}
        for row in classification["tests"]]}
    events = [event for row in inventory["tests"] for event in (
        dict(id=row["id"], event="start"),
        dict(id=row["id"], event="result", status="NOT_RUN" if row["ignored"] else "PASS"),
        dict(id=row["id"], event="stop"))]
    write_json(output / "inventory.json", inventory)
    write_json(output / "events.json", events)
    tests, status = platform_outcomes(inventory, events, classification, platform)
    pin = tomllib.loads((root / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
    record = dict(schema=1, kind="python-suite-run", source_revision=REVISION, worktree_dirty=False,
                  features="independent", platform=platform, architecture="x86_64", python_version="3.14.0",
                  interpreter_sha256="c" * 64, created_at="2026-10-23T00:00:00+00:00", inputs=inputs(root),
                  compiler_tools=dict(toolchain=pin, automatic_installation=False,
                                      rustc=f"rustc fixture\nrelease: {pin}\nhost: {target}", cargo=f"cargo {pin} (fixture)"),
                  inventory_sha256=sha256(output / "inventory.json"), events_sha256=sha256(output / "events.json"),
                  classification_sha256=sha256(root / BINDINGS), tests=tests, status=status, exit_code=0, timed_out=False)
    write_json(output / "receipt.json", record)
    return record


class PythonLifecycle(unittest.TestCase):
    def test_explicit_host_scope_retains_skips_without_excusing_applicable_or_missing_work(self):
        inventory = dict(schema=1, source="unittest-loader", tests=[
            dict(id="unix", ignored=True), dict(id="portable", ignored=False)])
        classification = dict(tests=[
            dict(id="python::unix", boundary="N", platforms=["linux", "macos"], platform_reason="Unix tool"),
            dict(id="python::portable", boundary="U")])
        events = [event for identity, status in (("unix", "NOT_RUN"), ("portable", "PASS"))
                  for event in (dict(id=identity, event="start"), dict(id=identity, event="result", status=status),
                                dict(id=identity, event="stop"))]
        tests, status = platform_outcomes(inventory, events, classification, "windows")
        self.assertEqual(status, "PASS")
        self.assertEqual(tests, [{"id": "python::portable", "status": "PASS"},
                                 {"id": "python::unix", "status": "NOT_RUN"}])
        self.assertEqual(platform_outcomes(inventory, events, classification, "linux")[1], "NOT_RUN")
        with self.assertRaisesRegex(ValueError, "observed skip"):
            platform_outcomes(inventory, events[3:], classification, "windows")
        failed = [dict(event, status="FAIL") if event.get("status") == "PASS" else event for event in events]
        self.assertEqual(platform_outcomes(inventory, failed, classification, "windows")[1], "FAIL")
        fixture_failure = events + [dict(id="fixture setup", event="result", status="FAIL")]
        self.assertEqual(platform_outcomes(inventory, fixture_failure, classification, "windows")[1], "FAIL")
        failed_unix = [dict(event, status="FAIL") if event.get("status") == "NOT_RUN" else event for event in events]
        with self.assertRaisesRegex(ValueError, "observed skip"):
            platform_outcomes(inventory, failed_unix, classification, "windows")
        unignored = dict(inventory, tests=[dict(row, ignored=False) for row in inventory["tests"]])
        with self.assertRaisesRegex(ValueError, "observed skip"):
            platform_outcomes(unignored, events, classification, "windows")

    def test_actual_callbacks_keep_subtest_failure_skip_and_expected_failure(self):
        class Cases(unittest.TestCase):
            def test_pass(self):
                pass
            def test_subtest(self):
                for value in [False, True]:
                    with self.subTest(value=value):
                        self.assertTrue(value)
            @unittest.skip("not executed")
            def test_skip(self):
                self.fail("must not execute")
            @unittest.expectedFailure
            def test_expected(self):
                self.fail("still a failed assertion")
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Cases)
        inventory = {"tests": [{"id": test.id(), "ignored": test._testMethodName == "test_skip"} for test in suite]}
        result = unittest.TextTestRunner(stream=io.StringIO(), resultclass=ObservedResult).run(suite)
        tests, status = outcomes(inventory, result.events)
        self.assertEqual(status, "FAIL")
        self.assertEqual({row["id"].rsplit(".", 1)[1]: row["status"] for row in tests},
                         dict(test_pass="PASS", test_subtest="FAIL", test_skip="NOT_RUN", test_expected="FAIL"))

    def test_class_setup_failure_cannot_become_empty_success(self):
        class Cases(unittest.TestCase):
            @classmethod
            def setUpClass(cls):
                raise RuntimeError("fixture unavailable")
            def test_unstarted(self):
                self.fail("must not execute")
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Cases)
        inventory = {"tests": [{"id": test.id(), "ignored": False} for test in suite]}
        result = unittest.TextTestRunner(stream=io.StringIO(), resultclass=ObservedResult).run(suite)
        tests, status = outcomes(inventory, result.events)
        self.assertEqual(status, "FAIL")
        self.assertEqual(tests[0]["status"], "NOT_RUN")

    def test_duplicate_unstarted_and_incomplete_callbacks_do_not_pass(self):
        inventory = {"tests": [{"id": "case", "ignored": False}]}
        start, stop = dict(id="case", event="start"), dict(id="case", event="stop")
        passed = dict(id="case", event="result", status="PASS")
        self.assertEqual(outcomes(inventory, [start, passed])[1], "NOT_RUN")
        for events in ([passed], [start, stop], [start, passed, stop, start, passed, stop],
                       [dict(id="unknown", event="result", status="PASS")]):
            with self.subTest(events=events), self.assertRaises(ValueError):
                outcomes(inventory, events)
        failed = dict(id="case", event="subtest", status="FAIL")
        self.assertEqual(outcomes(inventory, [start, failed, passed, stop])[1], "FAIL")


class PythonAdmission(unittest.TestCase):
    def test_platform_requires_compiler_host_but_not_identical_interpreter_architecture(self):
        with tempfile.TemporaryDirectory() as temp:
            root, output = Path(temp), Path(temp) / "attempt"
            record = fixture(root, output, target="aarch64-apple-darwin")
            # A translated Python interpreter can supervise a native compiler.
            self.assertEqual(record["architecture"], "x86_64")
            admitted = inspect_python_evidence(output / "receipt.json", REVISION, root)
            self.assertEqual(admitted["compiler_host"], "aarch64-apple-darwin")
            changed = dict(record, platform="windows")
            write_json(output / "receipt.json", changed)
            with self.assertRaisesRegex(ValueError, "platform disagrees"):
                inspect_python_evidence(output / "receipt.json", REVISION, root)
            for host in ("", "\nhost: x86_64-unknown-linux-gnu\nhost: aarch64-apple-darwin"):
                changed = dict(record, compiler_tools=dict(record["compiler_tools"],
                               rustc="rustc fixture\nrelease: 1.99.1" + host))
                write_json(output / "receipt.json", changed)
                with self.assertRaisesRegex(ValueError, "one native host"):
                    inspect_python_evidence(output / "receipt.json", REVISION, root)

    def test_missing_unpinned_or_installing_compiler_evidence_is_rejected(self):
        import copy
        with tempfile.TemporaryDirectory() as temp:
            root, output = Path(temp), Path(temp) / "attempt"
            record = fixture(root, output)
            for field, value in (("toolchain", "other"), ("automatic_installation", True),
                                 ("rustc", "release: 1.0.0"), ("cargo", "cargo 1.0.0 (fixture)")):
                changed = copy.deepcopy(record)
                changed["compiler_tools"][field] = value
                write_json(output / "receipt.json", changed)
                with self.subTest(field=field), self.assertRaisesRegex(ValueError, "pinned toolchain"):
                    inspect_python_evidence(output / "receipt.json", REVISION, root)
            del record["compiler_tools"]
            write_json(output / "receipt.json", record)
            with self.assertRaisesRegex(ValueError, "Malformed"):
                inspect_python_evidence(output / "receipt.json", REVISION, root)

    def test_replays_observations_instead_of_claimed_pass(self):
        with tempfile.TemporaryDirectory() as temp:
            root, output = Path(temp), Path(temp) / "attempt"
            record = fixture(root, output)
            self.assertEqual(inspect_python_evidence(output / "receipt.json", REVISION, root)["status"], "PASS")
            events = json.loads((output / "events.json").read_text())
            from verification.python_tests import execution_observations
            inventory = json.loads((output / "inventory.json").read_text())
            record["execution_observed"] = execution_observations(inventory, events)
            write_json(output / "receipt.json", record)
            self.assertEqual(inspect_python_evidence(output / "receipt.json", REVISION, root)["status"], "PASS")
            record["execution_observed"]["completed"] += 1
            write_json(output / "receipt.json", record)
            with self.assertRaisesRegex(ValueError, "execution observations"):
                inspect_python_evidence(output / "receipt.json", REVISION, root)
            del record["execution_observed"]  # Historical receipts without this additive field still decode.
            events[1]["status"] = "FAIL"
            write_json(output / "events.json", events)
            record["events_sha256"] = sha256(output / "events.json")
            write_json(output / "receipt.json", record)
            with self.assertRaisesRegex(ValueError, "observed lifecycle"):
                inspect_python_evidence(output / "receipt.json", REVISION, root)
            record.update(status="FAIL", exit_code=1)
            record["tests"][0]["status"] = "FAIL"
            write_json(output / "receipt.json", record)
            self.assertEqual(inspect_python_evidence(output / "receipt.json", REVISION, root)["status"], "FAIL")

    def test_identity_and_artifact_tampering_cannot_be_admitted(self):
        with tempfile.TemporaryDirectory() as temp:
            root, output = Path(temp), Path(temp) / "attempt"
            record = fixture(root, output)
            for change in [dict(worktree_dirty=True), dict(source_revision="b" * 40), dict(features="default"),
                           dict(python_version="2.7.0"), dict(inventory_sha256="d" * 64),
                           dict(events_sha256="d" * 64), dict(timed_out=True)]:
                with self.subTest(change=change):
                    write_json(output / "receipt.json", dict(record, **change))
                    with self.assertRaises(ValueError):
                        inspect_python_evidence(output / "receipt.json", REVISION, root)
            write_json(output / "receipt.json", record)
            (root / "scripts/fixture.py").write_text("# changed source\n")
            with self.assertRaisesRegex(ValueError, "Unrelated"):
                inspect_python_evidence(output / "receipt.json", REVISION, root)

    def test_classification_rejects_unknown_duplicate_or_consumer_identities(self):
        inventory = dict(schema=1, source="unittest-loader", tests=[dict(id="case", ignored=False)])
        good = dict(tests=[dict(id="python::case", boundary="U")])
        compare_inventory(inventory, good)
        with self.assertRaisesRegex(ValueError, "Unclassified.*python::case"):
            compare_inventory(inventory, dict(tests=[]))
        for change in [dict(tests=[]), dict(tests=good["tests"] * 2),
                       dict(tests=[dict(id="python::case", boundary="C")]),
                       dict(tests=[dict(id="python::other", boundary="U")])]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                compare_inventory(inventory, change)

        # Run the real fixed worker with a tiny suite: bad registration must
        # refuse before the test body has an effect; valid registration runs it.
        import contextlib
        import importlib.util
        from verification.python_tests import ROOT, execution_observations
        spec = importlib.util.spec_from_file_location("fixed_python_worker", ROOT / "scripts/python-test-driver.py")
        worker = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(worker)
        calls = []
        class WorkerCase(unittest.TestCase):
            def test_effect(self):
                calls.append("executed")
        case = WorkerCase("test_effect")
        observed_inventory = dict(schema=1, source="unittest-loader",
                                  tests=[dict(id=case.id(), ignored=False)])
        with tempfile.TemporaryDirectory() as temporary, contextlib.redirect_stderr(io.StringIO()):
            output = Path(temporary)
            suite = unittest.TestSuite([case])
            self.assertEqual(worker.execute_suite(suite, observed_inventory, dict(tests=[]), output, "linux"), 1)
            self.assertEqual(calls, [])
            self.assertEqual(json.loads((output / "events.json").read_text()), [])
            self.assertIn(case.id(), json.loads((output / "admission.json").read_text())["reason"])
            approved = dict(tests=[dict(id="python::" + case.id(), boundary="U")])
            (output / "valid").mkdir()
            self.assertEqual(worker.execute_suite(suite, observed_inventory, approved, output / "valid", "linux"), 0)
            self.assertEqual(calls, ["executed"])
            events = json.loads((output / "valid/events.json").read_text())
            evidence = execution_observations(observed_inventory, events)
            self.assertEqual((evidence["started"], evidence["completed"], evidence["status"]), (1, 1, "PASS"))
        for platforms, reason in (([], "empty"), (["windows", "windows"], "duplicate"),
                                  (["unknown"], "unsupported"), (["linux"], ""), (["linux"], 1)):
            change = dict(tests=[dict(id="python::case", boundary="U", platforms=platforms,
                                      platform_reason=reason)])
            with self.subTest(platforms=platforms), self.assertRaisesRegex(ValueError, "applicability"):
                compare_inventory(inventory, change)


class PythonReport(unittest.TestCase):
    def test_executable_report_keeps_failed_then_passing_tooling_attempts(self):
        import subprocess
        from verification.python_tests import ROOT
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            classification = json.loads((ROOT / BINDINGS).read_text())
            fixture(ROOT, root / "pass", classification)
            failing = fixture(ROOT, root / "fail", classification)
            events = json.loads((root / "fail/events.json").read_text())
            failed = next(row for row in failing["tests"] if row["status"] == "PASS")
            identity = failed["id"].removeprefix("python::")
            observed = [event for event in events if event["id"] == identity and event["event"] == "result"]
            self.assertEqual(len(observed), 1)
            observed[0]["status"] = "FAIL"
            write_json(root / "fail/events.json", events)
            failing["events_sha256"] = sha256(root / "fail/events.json")
            failed["status"] = "FAIL"
            failing.update(status="FAIL", exit_code=1)
            write_json(root / "fail/receipt.json", failing)
            command = [sys.executable, str(ROOT / "scripts/report-verification.py"),
                       "--receipt", str(root / "fail/receipt.json"), "--receipt", str(root / "pass/receipt.json"),
                       "--revision", REVISION, "--version", "0.0.0-dev", "--output", str(root / "report")]
            result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, timeout=20)
            self.assertEqual(result.returncode, 1, result.stderr)
            report = json.loads((root / "report/attempts.json").read_text())
            self.assertEqual([row["status"] for row in report["attempts"]], ["FAIL", "PASS"])
            self.assertTrue(all(row["admission"] == "ADMITTED" for row in report["attempts"]), report["attempts"])
            self.assertFalse(report["qualification"])
            self.assertFalse(report["suite_evidence"])
            text = (root / "report/attempts.md").read_text()
            self.assertIn("No empack artifact identity is established", text)
            self.assertIn("Python tooling observations", text)
