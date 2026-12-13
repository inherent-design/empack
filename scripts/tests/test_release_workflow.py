"""Execute the release workflow's channel classification against supported tags."""
import os
import fnmatch
import re
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib
import textwrap
import unittest


class ReleaseChannelContracts(unittest.TestCase):
    def test_scheduled_native_consumers_wait_for_the_bootstrap_producer(self):
        workflow = (Path(__file__).parents[2] / ".github/workflows/live-compatibility.yml").read_text()
        headers = list(re.finditer(r"^  ([\w-]+):\n", workflow, re.MULTILINE))
        jobs = {
            match[1]: workflow[match.end():headers[index + 1].start() if index + 1 < len(headers) else len(workflow)]
            for index, match in enumerate(headers)
        }
        self.assertIn("uses: ./.github/workflows/bootstrap.yml", jobs["bootstrap"])
        for name, consumer in (("probes", "scripts/check-live-compatibility.py"),
                               ("rolling-survey", "cargo build")):
            with self.subTest(job=name):
                body = jobs[name]
                self.assertIn("needs: bootstrap", body)
                self.assertIn("name: bootstrap-jar", body)
                self.assertIn("path: bootstrap/target", body)
                self.assertLess(body.index("name: bootstrap-jar"), body.index(consumer))

    def test_python_host_evidence_is_produced_and_forwarded_without_repeating_linux(self):
        root = Path(__file__).parents[2]
        pr = (root / ".github/workflows/pr-ci.yml").read_text()
        release = (root / ".github/workflows/release.yml").read_text()
        native = pr.split("  test:", 1)[1].split("  live:", 1)[0]
        self.assertIn("python scripts/verify.py python --output target/verification-native-python", native)
        self.assertIn("if: matrix.target != 'x86_64-unknown-linux-gnu'", native)
        self.assertIn("name: verification-python-${{ matrix.target }}", native)
        auxiliary = release.split("  auxiliary:", 1)[1].split("  candidate-gate:", 1)[0]
        self.assertIn("if: runner.os != 'Linux'", auxiliary)
        self.assertIn("name: candidate-python-native-${{ matrix.os }}", auxiliary)
        gate = release.split("  candidate-gate:", 1)[1].split("  release:", 1)[0]
        self.assertIn("pattern: candidate-python-native-*", gate)
        self.assertIn('test "${#python_receipts[@]}" -eq 3', gate)
        self.assertIn('python_args+=(--tooling "$record")', gate)
        self.assertIn('"${python_args[@]}"', gate)

    def test_numbered_and_unnumbered_prereleases_are_not_stable(self):
        bash = "bash"
        if os.name == "nt":
            # PATH's bash.exe can be the WSL launcher, not the runner's Git Bash.
            git = shutil.which("git")
            self.assertIsNotNone(git, "Git for Windows is required for the workflow test")
            bash = str(Path(git).resolve().parents[1] / "bin" / "bash.exe")
            self.assertTrue(Path(bash).is_file(), f"Git Bash is missing: {bash}")
        workflow = (Path(__file__).parents[2] / ".github/workflows/release.yml").read_text()
        step = workflow.split("      - id: channel\n", 1)[1].split("\n      - ", 1)[0]
        script = textwrap.dedent(step.split("        run: |\n", 1)[1])
        cases = [("v0.6.0", "stable", "false")]
        cases += [(f"v0.6.0-{phase}{suffix}", phase, "true")
                  for phase in ("alpha", "beta", "rc") for suffix in ("", ".1", ".10")]
        for tag, channel, prerelease in cases:
            with self.subTest(tag=tag), tempfile.TemporaryDirectory() as root:
                output = Path(root) / "output"
                subprocess.run([bash, "-eu", "-c", script], check=True, cwd=root,
                               env={**os.environ, "GITHUB_REF_NAME": tag, "GITHUB_OUTPUT": "output"})
                self.assertEqual(output.read_text(), f"level={channel}\nprerelease={prerelease}\n")

    def test_parser_producer_is_shared_and_required_before_candidate_publication(self):
        root = Path(__file__).parents[2]
        release = (root / '.github/workflows/release.yml').read_text()
        pr = (root / '.github/workflows/pr-ci.yml').read_text()
        source = release.split('  source:', 1)[1].split('  bootstrap:', 1)[0]
        self.assertIn('actions: read', source)
        self.assertIn('github.event.deleted != true', source)
        self.assertIn('publication_version', source)
        self.assertLess(source.index('publication_version'),
                        source.index('scripts/ci-verification.py release-source'))
        self.assertIn('scripts/ci-verification.py release-source', source)
        self.assertIn('needs: source', release.split('  bootstrap:', 1)[1].split('  build:', 1)[0])
        publication = release.split('  release:', 1)[1]
        self.assertIn('needs: [source, archive-gate, candidate-gate]', publication)
        self.assertLess(publication.index('scripts/ci-verification.py release-source'),
                        publication.index('uses: softprops/action-gh-release'))
        steps = publication.split('\n      - ')
        upload = next(index for index, step in enumerate(steps)
                      if step.startswith('uses: softprops/action-gh-release'))
        self.assertIn('scripts/ci-verification.py release-source', steps[upload - 1])
        self.assertLess(publication.index('Generate release notes'),
                        publication.index('scripts/ci-verification.py release-source'))
        action = (root / '.github/actions/prism-parser/action.yml').read_text()
        tooling = pr.split('  tooling:', 1)[1].split('\n  lint:', 1)[0]
        self.assertEqual(tooling.count('run: mise run check:docs'), 1)
        self.assertLess(tooling.index('run: mise run check:docs'),
                        tooling.index('uses: ./.github/actions/rust-toolchain'))
        self.assertIn('install_args: dprint', tooling)
        tasks = tomllib.loads((root / 'mise.toml').read_text())['tasks']
        docs = tasks['check:docs']
        self.assertIn('format:markdown:check', docs['depends'])
        for field in ('run', 'run_windows'):
            self.assertIn('scripts/check-docs.py', docs[field])
            for scope in ('README.md', 'CONTRIBUTING.md', 'AGENTS.md', 'docs', 'spec',
                          'tests/verification', 'tests/fixtures'):
                self.assertIn(scope, docs[field].split())
        self.assertIn('uses: ./.github/actions/prism-parser', release)
        self.assertIn('uses: ./.github/actions/prism-parser', pr)
        self.assertIn('--qmake qmake6', action)
        self.assertIn('7d2d3c1ec6fcf8255ebacd02d9f792688575dfb4', action)
        gate = release.split('  candidate-gate:', 1)[1].split('\n  release:', 1)[0]
        self.assertIn('needs: [archive-gate, consumer, auxiliary, candidate-execution]', gate)
        self.assertIn('name: consumer-prism', gate)
        self.assertIn('--consumer .git/candidate-consumer/prism.json', gate)
        auxiliary = release.split('  auxiliary:', 1)[1].split('  candidate-gate:', 1)[0]
        for graph in ('minimal', 'all'):
            self.assertIn(f'scripts/verify.py doctest --test-features {graph} --output .git/candidate-doctest/{graph}', auxiliary)
        self.assertIn('name: candidate-doctest-${{ matrix.os }}', auxiliary)
        self.assertIn('pattern: candidate-doctest-*', gate)
        self.assertIn('test "${#doctest_records[@]}" -eq 6', gate)
        self.assertIn('doctest_args+=(--doctest "$record")', gate)
        self.assertIn('"${doctest_args[@]}"', gate)

    def test_native_live_candidate_execution_uses_admitted_products_and_retains_failed_observations(self):
        workflow = (Path(__file__).parents[2] / ".github/workflows/release.yml").read_text()
        producer = workflow.split("  candidate-execution:", 1)[1].split("  candidate-gate:", 1)[0]
        gate = workflow.split("  candidate-gate:", 1)[1].split("  release:", 1)[0]
        for target in ("x86_64-unknown-linux-gnu", "aarch64-apple-darwin", "x86_64-pc-windows-msvc"):
            self.assertIn("target: " + target, producer)
        self.assertIn("name: checked-native-archives", producer)
        self.assertIn("name: candidate-auxiliary-${{ matrix.os }}", producer)
        self.assertIn("scripts/check-candidate-execution.py --payload", producer)
        self.assertNotIn("cargo build", producer)
        self.assertIn('java-version: "8"', producer)
        self.assertIn('java-version: "21"', producer)
        self.assertIn("distribution: zulu", producer)
        self.assertIn("always() && needs.archive-gate.result == 'success'", producer)
        self.assertIn("pattern: candidate-execution-*", gate)
        self.assertIn('test "${#execution_records[@]}" -eq 3', gate)
        self.assertIn('execution_args+=(--execution "$record")', gate)
        self.assertIn("always() && needs.archive-gate.result == 'success'", gate)
        self.assertNotIn("needs.candidate-execution.result == 'success'", gate)

    def test_archive_and_cross_builds_use_the_audited_producer_and_pinned_cross(self):
        root = Path(__file__).parents[2]
        release = (root / ".github/workflows/release.yml").read_text()
        pr = (root / ".github/workflows/pr-ci.yml").read_text()
        # Artifact availability follows the job graph, not step order in YAML.
        # Every downloader must wait for the producer, directly or transitively.
        headers = list(re.finditer(r"^  ([\w-]+):\n", release, re.MULTILINE))
        jobs = {
            match[1]: release[match.end():headers[index + 1].start() if index + 1 < len(headers) else len(release)]
            for index, match in enumerate(headers)
        }
        def dependencies(job, seen=None):
            seen = set() if seen is None else seen
            needs = re.search(r"^    needs: (.+)$", jobs[job], re.MULTILINE)
            for dependency in re.findall(r"[\w-]+", needs[1] if needs else ""):
                self.assertIn(dependency, jobs)
                if dependency not in seen:
                    seen.add(dependency)
                    dependencies(dependency, seen)
            return seen
        consumers = [name for name, body in jobs.items() if "name: bootstrap-jar" in body]
        self.assertTrue(consumers)
        for name in consumers:
            self.assertIn("bootstrap", dependencies(name), f"{name} can download before bootstrap finishes")
        build = release.split("  build:", 1)[1].split("  test-archives:", 1)[0]
        self.assertEqual(build.count("scripts/release-artifacts.py build "), 1)
        self.assertIn('--compilation "$PRODUCT_COMPILATION"', build)
        self.assertIn('compilation=".git/product-build/${{ github.run_id }}-${{ github.run_attempt }}"', build)
        self.assertLess(build.index("scripts/release-artifacts.py build "), build.index("name: Package archive"))
        self.assertNotIn("run: cargo build", build)
        self.assertNotIn("run: cross build", build)
        # A compiler error occurs before archive creation. Its diagnostic upload
        # must not depend on packaging or the successful build's environment.
        diagnostics = build.split("      - name: Retain compilation diagnostics", 1)[1].split("      - name: Package archive", 1)[0]
        self.assertIn("if: always()", diagnostics)
        self.assertIn("name: product-compilation-${{ matrix.target }}", diagnostics)
        self.assertIn("path: .git/product-build/${{ github.run_id }}-${{ github.run_attempt }}/", diagnostics)
        self.assertIn("include-hidden-files: true", diagnostics)
        self.assertNotIn("$PRODUCT_COMPILATION", diagnostics)
        self.assertLess(build.index("scripts/release-artifacts.py build "), build.index("name: Retain compilation diagnostics"))
        self.assertLess(build.index("name: Retain compilation diagnostics"), build.index("name: Package archive"))
        gate = release.split("  archive-gate:", 1)[1].split("  consumer:", 1)[0]
        patterns = re.findall(r"^          pattern: (.+)$", gate, re.MULTILINE)
        diagnostic_name = diagnostics.split("name: ", 1)[1].splitlines()[0].strip()
        expected = []
        candidates = ["release-source-verification", "bootstrap-jar", "release-unrelated-report"]
        for target in ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu",
                       "x86_64-apple-darwin", "aarch64-apple-darwin", "x86_64-pc-windows-msvc"):
            names = [prefix + target for prefix in ("release-build-", "release-test-")]
            expected.extend(names)
            candidates.extend([*names, diagnostic_name.replace("${{ matrix.target }}", target)])
        selected = [name for pattern in patterns for name in candidates
                    if fnmatch.fnmatchcase(name, pattern)]
        self.assertCountEqual(selected, expected,
                              "download exactly five build and five execution artifacts, without source or diagnostic reports")
        for workflow in (release, pr):
            self.assertIn("tool: cross@0.2.5", workflow)
            self.assertIn("uses: ./.github/workflows/bootstrap.yml", workflow)
            self.assertNotIn("bootstrap/tests/test_bootstrap.py", workflow,
                             "packaged host checks belong to the earlier shared bootstrap gate")
        bootstrap = (root / ".github/workflows/bootstrap.yml").read_text()
        hosts = bootstrap.split("  hosts:", 1)[1]
        self.assertIn("needs: build", hosts)
        self.assertIn("if: inputs.test", hosts)
        self.assertIn("os: windows-latest", hosts)
        self.assertIn('java: "8"', hosts)
        self.assertIn('java: "25"', hosts)
        self.assertRegex(hosts, r'java: "21\.0\.3"\s+distribution: microsoft')
        self.assertIn("os: macos-26", hosts)
        self.assertIn("name: bootstrap-jar", hosts)
        self.assertIn('if: inputs.version != \'\'', hosts)
        self.assertIn('scripts/prepare-release.py --version "${RELEASE_VERSION#v}"', hosts)
        self.assertIn("bootstrap/tests/test_bootstrap.py", hosts)
        self.assertIn("scripts/check-prism-bootstrap.py --prism-source .git/prism-source", hosts)
        self.assertIn("bootstrap/target/prism-bootstrap.json", hosts)
        self.assertIn("'--release-inputs', '.git/bootstrap-inputs.json'", hosts)
        self.assertIn('release_inputs=(--release-inputs .git/bootstrap-inputs.json)', hosts)
        self.assertIn("7d2d3c1ec6fcf8255ebacd02d9f792688575dfb4", hosts)
        self.assertIn("if: always()", hosts)
        self.assertIn("--builder cross --output .git/cross-product-build", pr)
        self.assertIn("name: verification-cross-product-build", pr)


if __name__ == "__main__":
    unittest.main()
