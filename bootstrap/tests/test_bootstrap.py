"""Execute the packaged JAR; fixture engines do not implement pack management."""
import argparse
import hashlib
import http.server
import io
import json
import os
from pathlib import Path
import signal
import shutil
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import time
import tarfile
import unittest
import warnings
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT.parent / "scripts"))
from verification.compiler import compiler_environment

JAR = ROOT / "target/empack-bootstrap.jar"
JAVA = str(Path(os.environ["JAVA_HOME"]) / "bin/java") if "JAVA_HOME" in os.environ else "java"
_fixture_home = None
_engine = None


def native_engine():
    global _fixture_home, _engine
    if _engine is None:
        _fixture_home = tempfile.TemporaryDirectory(prefix="empack bootstrap native fixture ")
        _engine = Path(_fixture_home.name) / ("engine.exe" if os.name == "nt" else "engine")
        subprocess.run(["rustc", "--edition=2024", str(ROOT / "tests/fixtures/engine.rs"),
                        "-o", str(_engine)], check=True, env=compiler_environment(os.environ))
    return _engine


def tearDownModule():
    if _fixture_home is not None:
        _fixture_home.cleanup()


class BootstrapTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if not JAR.is_file():
            raise RuntimeError("Build the bootstrap JAR explicitly before executing its tests")
        cls.engine = native_engine()

    def invoke(self, *args, **kwargs):
        return subprocess.run([JAVA, "-Dfile.encoding=UTF-8", "-jar", str(JAR), *args], capture_output=True,
                              timeout=20, **kwargs)

    def test_diagnostics_keep_untrusted_labels_on_one_line(self):
        unknown = self.invoke("--unknown\nFAKE\u202e", "value")
        self.assertEqual(unknown.returncode, 2)
        self.assertEqual(unknown.stdout, b"")
        self.assertIn(b"\\u{a}FAKE", unknown.stderr)
        self.assertNotIn(b"\nFAKE", unknown.stderr)
        self.assertNotIn("\u202e".encode(), unknown.stderr)
        with tempfile.TemporaryDirectory() as temporary:
            missing = Path(temporary) / "missing\nFAKE"
            result = self.invoke("--engine-version", "0.8.5-beta", "--engine", str(missing),
                                 "--", "--fixture-argv")
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, b"")
            self.assertNotIn(b"\nFAKE", result.stderr)
            self.assertFalse(missing.exists())

    def test_packaged_help_and_version(self):
        help_result = self.invoke("--help")
        self.assertEqual(help_result.returncode, 0, help_result.stderr)
        self.assertIn(b"--engine-version", help_result.stdout)
        version = self.invoke("--version")
        self.assertEqual(version.returncode, 0, version.stderr)
        self.assertTrue(version.stdout.startswith(b"empack-bootstrap "))
        identity = JAR.with_suffix(".json")
        if identity.is_file():
            expected = json.loads(identity.read_text())["version"]
            self.assertEqual(version.stdout.decode().strip(), "empack-bootstrap " + expected)

    def test_packaged_project_license_is_retained_separately_from_dependencies(self):
        with zipfile.ZipFile(JAR) as archive:
            self.assertEqual(archive.read("META-INF/empack/LICENSE"),
                             (ROOT.parent / "LICENSE").read_bytes())
            self.assertIn("META-INF/LICENSE.txt", archive.namelist())
            self.assertIn("META-INF/NOTICE.txt", archive.namelist())

    def test_packaged_base_classes_target_java8(self):
        with zipfile.ZipFile(JAR) as archive:
            classes = [n for n in archive.namelist()
                       if n.endswith(".class") and not n.startswith("META-INF/versions/")]
            self.assertTrue(classes)
            for name in classes:
                header = archive.read(name)[:8]
                self.assertEqual(header[:4], b"\xca\xfe\xba\xbe", name)
                self.assertLessEqual(struct.unpack(">H", header[6:8])[0], 52, name)

    def test_literal_engine_argv_streams_and_status_are_preserved(self):
        # Unicode static inputs have their own required file-route test below.
        # Literal JVM ingress limits are retained by probe_encoding.py, not
        # silently treated as successful Unicode consumer qualification.
        args = ["--", "value with spaces", "ASCII", "", "line\nbreak", "$(display only)",
                'quoted"value', '"whole"', '"a"b"', "C:\\literal\\tail\\", "--after-quote"]
        data = b"console input\n\x00\xff"
        result = self.invoke("--engine-version", "0.8.5-beta", "--engine", str(self.engine),
                             "--", "--fixture-argv", *args, input=data)
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertEqual(result.stderr, b"fixture returned 7\n")
        count = struct.unpack(">I", result.stdout[:4])[0]
        self.assertEqual(count, len(args))
        offset, actual = 4, []
        for _ in range(count):
            length = struct.unpack(">I", result.stdout[offset:offset + 4])[0]
            offset += 4
            actual.append(result.stdout[offset:offset + length].decode("utf-8"))
            offset += length
        self.assertEqual(actual, args)
        self.assertEqual(result.stdout[offset:], data)

    def test_invocation_file_preserves_unicode_and_runtime_boundary_after_relocation(self):
        with tempfile.TemporaryDirectory(prefix="empack-file-invocation-") as temporary:
            original = Path(temporary) / "original 日本語"
            tools = original / ".empack-tools"
            tools.mkdir(parents=True)
            (original / ".minecraft").mkdir()
            shutil.copyfile(JAR, tools / "empack-bootstrap.jar")
            shutil.copy2(self.engine, tools / ("empack.exe" if os.name == "nt" else "empack"))
            arguments = ["--fixture-argv", "日本語", "café", "😀", "", "line\nbreak", "--",
                         'quoted"value', '"whole"', "--after-quote"]
            document = {"schema": "empack-bootstrap-invocation/1", "engine_version": "0.8.5-beta",
                        "arguments": arguments, "append_arguments": True}
            record = tools / "launch.json"
            record.write_text(json.dumps(document, ensure_ascii=False), encoding="utf-8")
            before = record.read_bytes()
            relocated = original.with_name("moved 日本語 pack")
            original.rename(relocated)
            dynamic = ["runtime argument", "example-secret-not-for-disk"]
            result = subprocess.run([JAVA, "-Dfile.encoding=UTF-8", "-jar",
                                     "../.empack-tools/empack-bootstrap.jar", "--invocation-file",
                                     "../.empack-tools/launch.json", "--", *dynamic],
                                    cwd=relocated / ".minecraft", input=b"console input",
                                    capture_output=True, timeout=20)
            self.assertEqual(result.returncode, 7, result.stderr)
            actual, position = [], 4
            count = struct.unpack(">I", result.stdout[:4])[0]
            for _ in range(count):
                length = struct.unpack(">I", result.stdout[position:position + 4])[0]
                position += 4
                actual.append(result.stdout[position:position + length].decode("utf-8"))
                position += length
            self.assertEqual(actual, arguments[1:] + dynamic)
            self.assertEqual(result.stdout[position:], b"console input")
            self.assertEqual(result.stderr, b"fixture returned 7\n")
            self.assertEqual((relocated / ".empack-tools/launch.json").read_bytes(), before)
            self.assertNotIn(dynamic[1].encode(), before)
            self.assertEqual(sorted(p.name for p in (relocated / ".empack-tools").iterdir()),
                             sorted(["launch.json", "empack-bootstrap.jar", "empack.exe" if os.name == "nt" else "empack"]))

    def test_authenticated_argument_transfer_preserves_exact_values_and_streams(self):
        values = ["", "日本語 😀", 'quoted"value', '"whole"', "C:\\tail\\", "${HOME}", "--after"]
        with tempfile.TemporaryDirectory() as folder:
            record = Path(folder) / "synthetic.json"
            record.write_text(json.dumps(["transferred-engine", str(self.engine), "--fixture-argv", *values]), encoding="utf-8")
            result = subprocess.run([JAVA, "-cp", os.pathsep.join([str(JAR), str(ROOT / "target/test-classes")]),
                                     "design.inherent.empack.bootstrap.FixtureMain", "arguments-file", str(record)],
                                    input=b"separate input\x00\xff", capture_output=True, timeout=20)
            self.assertEqual(result.returncode, 7, result.stderr)
            count = struct.unpack(">I", result.stdout[:4])[0]
            self.assertEqual(count, len(values))
            offset, actual = 4, []
            for _ in range(count):
                length = struct.unpack_from(">I", result.stdout, offset)[0]
                offset += 4
                actual.append(result.stdout[offset:offset + length].decode("utf-8"))
                offset += length
            self.assertEqual(actual, values)
            self.assertEqual(result.stdout[offset:], b"separate input\x00\xff")
            self.assertEqual(result.stderr, b"fixture returned 7\n")
            record.write_text(json.dumps(["transferred-engine", str(self.engine), "--fixture-replay-arguments"]), encoding="utf-8")
            replay = subprocess.run([JAVA, "-cp", os.pathsep.join([str(JAR), str(ROOT / "target/test-classes")]),
                                     "design.inherent.empack.bootstrap.FixtureMain", "arguments-file", str(record)],
                                    input=b"", capture_output=True, timeout=20)
            self.assertEqual(replay.returncode, 0, replay.stderr)
            self.assertEqual(replay.stdout, b"argument replay refused\n")

    def test_invocation_file_rejects_invalid_inputs_without_delegation(self):
        document = {"schema": "empack-bootstrap-invocation/1", "engine_version": "0.8.5-beta",
                    "arguments": ["--fixture-argv"], "append_arguments": False}
        good = json.dumps(document).encode()
        variants = {"truncated": good[:-1], "invalid-utf8": b"\xff", "trailing": good + b" {}",
                    "duplicate": good[:-1] + b', "engine_version":"0.8.5-beta"}',
                    "oversized": b" " * (1024 * 1024 + 1), "comment": b"/* comment */" + good}
        for name, change in {
            "unknown-field": {"unexpected": "private-value-must-not-be-echoed"},
            "wrong-schema": {"schema": "other/1"}, "version-null": {"engine_version": None},
            "no-arguments": {"arguments": []}, "nonstring": {"arguments": [123]},
            "nul": {"arguments": ["bad\0value"]}, "surrogate": {"arguments": ["\ud800"]},
            "append-not-boolean": {"append_arguments": "false"},
            "many-arguments": {"arguments": [""] * 4097},
            "long-argument": {"arguments": ["a" * 65537]},
        }.items():
            variants[name] = json.dumps(dict(document, **change)).encode()
        with tempfile.TemporaryDirectory() as temporary:
            tools = Path(temporary) / ".empack-tools"
            tools.mkdir()
            record = tools / "prepare.json"
            for label, content in variants.items():
                with self.subTest(label=label):
                    record.write_bytes(content)
                    result = self.invoke("--engine", str(self.engine), "--invocation-file", str(record))
                    self.assertNotEqual(result.returncode, 0)
                    self.assertNotEqual(result.returncode, 7)
                    self.assertEqual(result.stdout, b"")
                    self.assertIn(b"Invalid bootstrap invocation file", result.stderr)
                    self.assertNotIn(b"private-value-must-not-be-echoed", result.stderr)
                    self.assertEqual(record.read_bytes(), content)
            record.write_bytes(good)
            for extra in [("--", "unexpected-runtime"), ("--engine-version", "0.8.5-beta")]:
                with self.subTest(extra=extra):
                    result = self.invoke("--engine", str(self.engine), "--invocation-file", str(record), *extra)
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertEqual(result.stdout, b"")
            if os.name != "nt":
                record.unlink()
                other = Path(temporary) / "other.json"
                other.write_bytes(good)
                record.symlink_to(other)
                result = self.invoke("--engine", str(self.engine), "--invocation-file", str(record))
                self.assertEqual(result.returncode, 1)
                self.assertEqual(result.stdout, b"")
                self.assertEqual(other.read_bytes(), good)
                record.unlink()
            else:
                record.unlink()
            tools.rmdir()
            outside = Path(temporary) / "outside"
            outside.mkdir()
            (outside / "prepare.json").write_bytes(good)
            if os.name == "nt":
                subprocess.run(["cmd", "/d", "/c", "mklink", "/J", str(tools), str(outside)],
                               check=True, capture_output=True)
            else:
                tools.symlink_to(outside, target_is_directory=True)
            try:
                result = self.invoke("--engine", str(self.engine), "--invocation-file", str(record))
                self.assertEqual(result.returncode, 1)
                self.assertEqual(result.stdout, b"")
                self.assertEqual((outside / "prepare.json").read_bytes(), good)
            finally:
                if os.name == "nt":
                    tools.rmdir()
                else:
                    tools.unlink()

    def test_invocation_capture_is_not_reopened_after_validation(self):
        with tempfile.TemporaryDirectory() as temporary:
            tools = Path(temporary) / ".empack-tools"
            tools.mkdir()
            record = tools / "prepare.json"
            record.write_text(json.dumps({"schema": "empack-bootstrap-invocation/1",
                                          "engine_version": "0.8.5-beta", "arguments": ["--fixture-argv", "captured"],
                                          "append_arguments": False}), encoding="utf-8")
            classpath = os.pathsep.join([str(JAR), str(ROOT / "target/test-classes")])
            result = subprocess.run([
                JAVA, "-Dfile.encoding=UTF-8", "-cp", classpath,
                "design.inherent.empack.bootstrap.FixtureMain", "captured-invocation", str(record),
                "--engine", str(self.engine), "--invocation-file", str(record)],
                input=b"stdin", capture_output=True, timeout=20)
            self.assertEqual(result.returncode, 7, result.stderr)
            self.assertEqual(result.stdout, struct.pack(">II", 1, 8) + b"capturedstdin")
            self.assertEqual(record.read_text(), "invalid replacement must not execute")

    def test_newer_local_engine_does_not_replace_requested_version(self):
        result = self.invoke("--engine-version", "0.8.4-beta", "--engine", str(self.engine),
                             "--", "--fixture-argv")
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"does not report requested version 0.8.4-beta", result.stderr)
        self.assertEqual(result.stdout, b"")

    def test_development_engine_requires_explicit_opt_in(self):
        environment = dict(os.environ, EMPACK_FIXTURE_VERSION="0.0.0-dev")
        args = ["--engine-version", "0.8.5-beta", "--engine", str(self.engine)]
        denied = self.invoke(*args, "--", "--fixture-argv", env=environment)
        self.assertEqual(denied.returncode, 1)
        accepted = self.invoke(*args, "--development-engine", "--", "--fixture-argv",
                               env=environment, input=b"")
        self.assertEqual(accepted.returncode, 7, accepted.stderr)

    def test_missing_cancellation_capability_is_refused_before_delegation(self):
        result = self.invoke("--engine-version", "0.8.5-beta", "--engine", str(self.engine),
                             "--", "--fixture-argv",
                             env=dict(os.environ, EMPACK_FIXTURE_PROTOCOL="missing"))
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout, b"")
        self.assertIn(b"bootstrap cancellation protocol 1", result.stderr)
        self.assertIn(b"0.8.5-beta", result.stderr)

    def test_versions_and_duplicate_options_fail_before_engine_execution(self):
        for version in ["latest", ">=0.8.5", "v0.8.5-beta", "0.8.5-beta\n", "0.08.5",
                        "0.8.5-rc.01", "../0.8.5", "0.0.0-dev"]:
            with self.subTest(version=version):
                result = self.invoke("--engine-version", version, "--engine", str(self.engine),
                                     "--", "--fixture-argv")
                self.assertEqual(result.returncode, 2)
                self.assertEqual(result.stdout, b"")
        control = self.invoke("--unexpected-\x1b]52;c;YQ==\x07", "value")
        self.assertEqual(control.returncode, 2)
        self.assertNotIn(b"\x1b", control.stderr)
        self.assertNotIn(b"\x07", control.stderr)
        self.assertIn(b"\\u{1b}]52", control.stderr)
        repeated = self.invoke("--engine-version", "0.8.5-beta", "--engine-version", "0.8.5-beta",
                               "--engine", str(self.engine), "--", "--fixture-argv")
        self.assertEqual(repeated.returncode, 2)

    @unittest.skipIf(os.name == "nt", "Native executable symlink fixture is Unix-specific")
    def test_explicit_engine_symlink_is_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            link = Path(folder) / "engine"
            link.symlink_to(self.engine)
            result = self.invoke("--engine-version", "0.8.5-beta", "--engine", str(link),
                                 "--", "--fixture-argv")
            self.assertEqual(result.returncode, 1)
            self.assertIn(b"executable regular file", result.stderr)

    def test_jvm_termination_cancels_and_waits_for_native_cleanup(self):
        # Windows kill uses TerminateProcess; it must still close the invocation
        # connection and reach native cancellation without a Java shutdown hook.
        for termination in ((None,) if os.name == "nt" else (signal.SIGTERM, signal.SIGKILL)):
            with self.subTest(termination=termination), tempfile.TemporaryDirectory() as folder:
                ready = Path(folder) / "ready"
                process = subprocess.Popen([
                    JAVA, "-jar", str(JAR), "--engine-version", "0.8.5-beta", "--engine",
                    str(self.engine), "--", "--fixture-wait", str(ready),
                ], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                child = None
                try:
                    deadline = time.monotonic() + 10
                    while not ready.exists() and process.poll() is None and time.monotonic() < deadline:
                        time.sleep(0.02)
                    self.assertTrue(ready.exists(), "Native engine did not complete the cancellation handshake")
                    child = int(ready.read_text())
                    if termination is None:
                        process.kill()
                    else:
                        process.send_signal(termination)
                    stdout, stderr = process.communicate(timeout=10)
                    self.assertEqual(stdout, b"")
                    self.assertIn(b"fixture retired; recovery evidence cleared", stderr)
                    if termination == signal.SIGTERM:
                        self.assertEqual(process.returncode, 130, stderr)
                        self.assertIn(b"waiting for cleanup", stderr)
                    # Reparented children can remain briefly visible as zombies. Verify
                    # the absence of a live owned process rather than mistaking reaping
                    # latency for a still-running engine.
                    if os.name != "nt":
                        state = subprocess.run(["ps", "-o", "stat=", "-p", str(child)],
                                               capture_output=True, text=True, check=False).stdout.strip()
                        self.assertTrue(not state or state.startswith("Z"), state)
                finally:
                    if process.poll() is None:
                        process.kill()
                        process.communicate(timeout=10)

    @unittest.skipIf(os.name == "nt", "Unix JVM shutdown signal fixture")
    def test_shutdown_during_native_startup_still_delivers_cancellation(self):
        with tempfile.TemporaryDirectory() as folder:
            ready = Path(folder) / "starting"
            process = subprocess.Popen([
                JAVA, "-jar", str(JAR), "--engine-version", "0.8.5-beta", "--engine", str(self.engine),
                "--", "--fixture-late-wait", str(ready),
            ], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                deadline = time.monotonic() + 10
                while not ready.exists() and process.poll() is None and time.monotonic() < deadline:
                    time.sleep(0.01)
                self.assertTrue(ready.exists())
                process.terminate()
                stdout, stderr = process.communicate(timeout=10)
                self.assertEqual(process.returncode, 130, stderr)
                self.assertEqual(stdout, b"")
                self.assertIn(b"fixture retired; recovery evidence cleared", stderr)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.communicate(timeout=10)


class ArchiveTests(unittest.TestCase):
    """Container/target fixtures are data, not runnable or gameplay-qualified engines."""
    @staticmethod
    def header(target):
        if "windows" in target:
            result = bytearray(134)
            result[:2] = b"MZ"
            struct.pack_into("<I", result, 60, 128)
            result[128:134] = b"PE\0\0d\x86"
        else:
            result = bytearray(64)
            struct.pack_into("<II", result, 0, 0xfeedfacf, 0x0100000c)
        return bytes(result)

    def unpack(self, archive, folder, target):
        classpath = os.pathsep.join([str(JAR), str(ROOT / "target/test-classes")])
        return subprocess.run([JAVA, "-cp", classpath, "design.inherent.empack.bootstrap.FixtureMain",
                               "unpack", target, str(archive), str(folder)],
                              capture_output=True, timeout=20)

    @staticmethod
    def tar(entries):
        output = io.BytesIO()
        with tarfile.open(fileobj=output, mode="w:gz") as archive:
            for name, content, kind in entries:
                entry = tarfile.TarInfo(name)
                entry.type = kind
                entry.size = len(content) if kind == tarfile.REGTYPE else 0
                if kind == tarfile.SYMTYPE:
                    entry.linkname = "../outside"
                archive.addfile(entry, io.BytesIO(content) if kind == tarfile.REGTYPE else None)
        return output.getvalue()

    def test_tar_integrity_paths_and_entry_kinds(self):
        target = "aarch64-apple-darwin"
        payload = self.header(target)
        good = self.tar([(".", b"", tarfile.DIRTYPE), ("./empack", payload, tarfile.REGTYPE)])
        corrupt_crc = bytearray(good)
        corrupt_crc[-8] ^= 1
        samples = {
            "good": good,
            "licensed": self.tar([("LICENSE", (ROOT.parent / "LICENSE").read_bytes(), tarfile.REGTYPE),
                                  ("empack", payload, tarfile.REGTYPE)]),
            "truncated": good[:-1],
            "gzip-crc": bytes(corrupt_crc),
            "traversal": self.tar([("../outside", payload, tarfile.REGTYPE)]),
            "absolute": self.tar([("/empack", payload, tarfile.REGTYPE)]),
            "symlink": self.tar([("empack", b"", tarfile.SYMTYPE)]),
            "duplicate": self.tar([("empack", payload, tarfile.REGTYPE)] * 2),
            "wrong-target": self.tar([("empack", b"not an executable" * 8, tarfile.REGTYPE)]),
        }
        for label, archive_bytes in samples.items():
            with self.subTest(label=label), tempfile.TemporaryDirectory() as temporary:
                base = Path(temporary)
                archive, output = base / "archive.tar.gz", base / "output"
                archive.write_bytes(archive_bytes)
                output.mkdir()
                result = self.unpack(archive, output, target)
                if label in ("good", "licensed"):
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual(result.stdout.strip(), hashlib.sha256(payload).hexdigest().encode())
                else:
                    self.assertNotEqual(result.returncode, 0, label)
                self.assertFalse((base / "outside").exists())


    def test_zip_integrity_paths_and_duplicate_destinations(self):
        target = "x86_64-pc-windows-msvc"
        payload = self.header(target)
        def encode(names):
            output = io.BytesIO()
            with warnings.catch_warnings():
                warnings.simplefilter("ignore", UserWarning)
                with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_STORED) as archive:
                    for name in names:
                        archive.writestr(name, (ROOT.parent / "LICENSE").read_bytes() if name == "LICENSE" else payload)
            return output.getvalue()
        good = encode(["empack.exe"])
        corrupt = bytearray(good)
        with zipfile.ZipFile(io.BytesIO(good)) as archive:
            entry = archive.getinfo("empack.exe")
            offset = entry.header_offset + 30 + len(entry.filename.encode()) + len(entry.extra)
        corrupt[offset + len(payload) - 1] ^= 1
        samples = {"good": good, "licensed": encode(["empack.exe", "LICENSE"]),
                   "crc": bytes(corrupt), "truncated": good[:-1],
                   "duplicate": encode(["empack.exe", "empack.exe"]),
                   "traversal": encode(["../outside"])}
        for label, archive_bytes in samples.items():
            with self.subTest(label=label), tempfile.TemporaryDirectory() as temporary:
                base = Path(temporary)
                archive, output = base / "archive.zip", base / "output"
                archive.write_bytes(archive_bytes)
                output.mkdir()
                result = self.unpack(archive, output, target)
                self.assertEqual(result.returncode == 0, label in ("good", "licensed"), result.stderr)
                if label in ("good", "licensed"):
                    self.assertEqual(result.stdout.strip(), hashlib.sha256(payload).hexdigest().encode())
                self.assertFalse((base / "outside").exists())


class CacheTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.engine = native_engine()
        cls.certificates = tempfile.TemporaryDirectory(prefix="empack-bootstrap-tls-")
        folder = Path(cls.certificates.name)
        openssl = shutil.which("openssl")
        keytool = Path(JAVA).with_name("keytool.exe" if os.name == "nt" else "keytool")
        if not keytool.is_file():
            keytool = shutil.which("keytool")
        if not openssl or not keytool:
            raise RuntimeError("Bootstrap HTTPS fixtures require OpenSSL and Java keytool")
        cls.certificate, cls.key, cls.trust = folder / "certificate.pem", folder / "key.pem", folder / "trust.jks"
        subprocess.run([openssl, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
                        "-subj", "/CN=localhost", "-addext", "subjectAltName=DNS:localhost",
                        "-keyout", str(cls.key), "-out", str(cls.certificate)], check=True, capture_output=True)
        subprocess.run([str(keytool), "-importcert", "-noprompt", "-alias", "fixture", "-file",
                        str(cls.certificate), "-keystore", str(cls.trust), "-storetype", "JKS",
                        "-storepass", "fixture-password"], check=True, capture_output=True)

    @classmethod
    def tearDownClass(cls):
        cls.certificates.cleanup()

    def setUp(self):
        self.home = tempfile.TemporaryDirectory(prefix="empack-bootstrap-cache-")
        self.root = Path(self.home.name).resolve()
        self.cache = self.root / "cache"
        self.mode = "good"
        self.asset_requests = 0
        self.blocked = threading.Event()
        self.resume = threading.Event()
        import platform
        cpu = "aarch64" if platform.machine().lower() in ("aarch64", "arm64") else "x86_64"
        if os.name == "nt":
            self.target, self.extension, self.executable = "x86_64-pc-windows-msvc", "zip", "empack.exe"
        elif platform.system() == "Darwin":
            self.target, self.extension, self.executable = cpu + "-apple-darwin", "tar.gz", "empack"
        else:
            self.target, self.extension, self.executable = cpu + "-unknown-linux-gnu", "tar.gz", "empack"
        buffer = io.BytesIO()
        if self.extension == "zip":
            with zipfile.ZipFile(buffer, "w", compression=zipfile.ZIP_DEFLATED) as archive:
                archive.write(self.engine, self.executable)
        else:
            with tarfile.open(fileobj=buffer, mode="w:gz") as archive:
                archive.add(self.engine, arcname="./" + self.executable, recursive=False)
        self.payload = buffer.getvalue()
        fixture = self
        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_GET(self):
                try:
                    if self.path == "/delayed-headers":
                        fixture.blocked.set()
                        fixture.resume.wait(timeout=12)
                        self.send_response(200)
                        self.end_headers()
                    elif self.path == "/trickling-body":
                        self.send_response(200)
                        self.end_headers()
                        fixture.blocked.set()
                        for _ in range(30):
                            self.wfile.write(b".")
                            self.wfile.flush()
                            if fixture.resume.wait(timeout=0.2):
                                break
                    elif self.path.startswith("/api/releases/tags/v"):
                        version = self.path.removeprefix("/api/releases/tags/v")
                        asset = {"name": f"empack-{version}-{fixture.target}.{fixture.extension}",
                                 "size": len(fixture.payload),
                                 "digest": "sha256:" + hashlib.sha256(fixture.payload).hexdigest()}
                        if fixture.mode == "wrong-hash":
                            asset["digest"] = "sha256:" + "0" * 64
                        if fixture.mode == "missing-digest":
                            asset["digest"] = None
                        assets = None if fixture.mode == "invalid-assets" else [] if fixture.mode == "missing-asset" else [asset]
                        body = json.dumps({"tag_name": "v" + version, "draft": False, "assets": assets}).encode()
                        self.send_response(200)
                        self.send_header("Content-Length", str(len(body)))
                        self.end_headers()
                        self.wfile.write(body)
                    elif self.path.startswith("/assets/v"):
                        fixture.asset_requests += 1
                        if fixture.mode == "redirect-http":
                            self.send_response(302)
                            self.send_header("Location", f"http://localhost:{fixture.server.server_port}/unsafe")
                            self.end_headers()
                            return
                        self.send_response(200)
                        self.send_header("Content-Length", str(len(fixture.payload)))
                        self.end_headers()
                        if fixture.mode == "block-first" and fixture.asset_requests == 1:
                            self.wfile.write(fixture.payload[:16384])
                            self.wfile.flush()
                            fixture.blocked.set()
                            fixture.resume.wait(timeout=20)
                            self.wfile.write(fixture.payload[16384:])
                        elif fixture.mode == "truncated":
                            self.wfile.write(fixture.payload[:len(fixture.payload) // 2])
                        else:
                            self.wfile.write(fixture.payload)
                    else:
                        self.send_error(404)
                except (BrokenPipeError, ConnectionResetError, ssl.SSLError):
                    pass  # Expected when an interrupted JVM closes its own fixture connection.

        self.server = http.server.ThreadingHTTPServer(("localhost", 0), Handler)
        self.server.daemon_threads = True
        tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        tls.load_cert_chain(self.certificate, self.key)
        self.server.socket = tls.wrap_socket(self.server.socket, server_side=True)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        self.origin = f"https://localhost:{self.server.server_port}/"

    def tearDown(self):
        self.resume.set()
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)
        self.home.cleanup()

    def command(self, version="0.8.5-beta", *, offline=False, trusted=True):
        properties = [f"-Djavax.net.ssl.trustStore={self.trust}",
                      "-Djavax.net.ssl.trustStorePassword=fixture-password"] if trusted else []
        classpath = os.pathsep.join([str(JAR), str(ROOT / "target/test-classes")])
        return [JAVA, *properties, "-cp", classpath, "design.inherent.empack.bootstrap.FixtureMain",
                "resolve", self.origin, str(self.cache), version, str(offline).lower()]

    def invoke(self, version="0.8.5-beta", **kwargs):
        environment = dict(os.environ, EMPACK_FIXTURE_VERSION="0.8.6-beta" if self.mode == "wrong-version" else version)
        if self.mode == "missing-protocol":
            environment["EMPACK_FIXTURE_PROTOCOL"] = "missing"
        result = subprocess.run(self.command(version, **kwargs), env=environment, capture_output=True, timeout=40)
        if (os.name == "nt" and (b"Engine cache ACL admits a writer" in result.stderr
                or b"Engine cache object is owned by a different user" in result.stderr)
                and not getattr(type(self), "authority_observed", False)):
            type(self).authority_observed = True
            classpath = os.pathsep.join([str(JAR), str(ROOT / "target/test-classes")])
            observation = subprocess.run([JAVA, "-cp", classpath,
                "design.inherent.empack.bootstrap.FixtureMain", "cache-authority", str(self.cache)],
                capture_output=True, timeout=20)
            try:
                details = json.loads(observation.stdout)
            except (ValueError, UnicodeError):
                details = {"probe_status": observation.returncode, "error": "ACL observation unavailable"}
            print("Fixture cache authority: " + json.dumps(details), flush=True)
        return result

    def test_verified_first_use_and_offline_reuse(self):
        first = self.invoke()
        self.assertEqual(first.returncode, 0, first.stderr)
        engine = Path(first.stdout.decode().strip())
        self.assertEqual(engine.read_bytes(), self.engine.read_bytes())
        self.assertEqual(self.asset_requests, 1)
        self.assertIn(b"empack-bootstrap: Finding empack 0.8.5-beta", first.stderr)
        self.assertIn(b"empack-bootstrap: Downloading empack 0.8.5-beta", first.stderr)
        cached = self.invoke(offline=True)
        self.assertEqual(cached.returncode, 0, cached.stderr)
        self.assertEqual(first.stdout, cached.stdout)
        self.assertEqual(cached.stderr, b"")
        self.assertEqual(self.asset_requests, 1)

    def test_deadline_and_cancellation_bound_headers_and_trickling_bodies(self):
        classpath = os.pathsep.join([str(JAR), str(ROOT / "target/test-classes")])
        for path, mode, expected in (("delayed-headers", "deadline", b"deadline exceeded"),
                                     ("trickling-body", "deadline", b"deadline exceeded"),
                                     ("delayed-headers", "interrupt", b"interrupted")):
            with self.subTest(path=path, mode=mode):
                start = time.monotonic()
                result = subprocess.run([JAVA, f"-Djavax.net.ssl.trustStore={self.trust}",
                                         "-Djavax.net.ssl.trustStorePassword=fixture-password",
                                         "-cp", classpath, "design.inherent.empack.bootstrap.FixtureMain",
                                         "fetch", self.origin + path, "1800", mode],
                                        capture_output=True, timeout=5)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn(expected, result.stdout)
                self.assertLess(time.monotonic() - start, 4)

    def test_untrusted_tls_is_not_bypassed(self):
        result = self.invoke(trusted=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.asset_requests, 0)
        self.assertFalse(list(self.cache.rglob("ready.properties")))

    def test_failed_acquisition_never_publishes_an_engine(self):
        for mode in ("wrong-hash", "truncated", "redirect-http", "missing-digest", "invalid-assets",
                     "missing-asset", "wrong-version", "missing-protocol"):
            with self.subTest(mode=mode):
                self.mode = mode
                result = self.invoke()
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse(list(self.cache.rglob("ready.properties")))
                self.assertFalse(list(self.cache.rglob("private-*")))

    def test_concurrent_first_use_downloads_one_immutable_object(self):
        environment = dict(os.environ, EMPACK_FIXTURE_VERSION="0.8.5-beta")
        processes = [subprocess.Popen(self.command(), env=environment, stdout=subprocess.PIPE,
                                      stderr=subprocess.PIPE) for _ in range(2)]
        try:
            outcomes = [(p, *p.communicate(timeout=40)) for p in processes]
            for process, stdout, stderr in outcomes:
                self.assertEqual(process.returncode, 0, stderr)
            self.assertEqual(outcomes[0][1], outcomes[1][1])
            self.assertEqual(self.asset_requests, 1)
        finally:
            for process in processes:
                if process.poll() is None:
                    process.kill()
                    process.communicate(timeout=10)

    def test_interrupted_download_recovers_without_trusting_partial_bytes(self):
        self.mode = "block-first"
        process = subprocess.Popen(self.command(), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            self.assertTrue(self.blocked.wait(timeout=15), "Download did not enter the interrupted fixture")
            process.kill()
            process.communicate(timeout=10)
            self.resume.set()
            self.mode = "good"
            result = self.invoke()
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(self.asset_requests, 2)
            self.assertFalse(list(self.cache.rglob("private-*")))
            self.assertFalse(list(self.cache.rglob("pending.properties")))
        finally:
            self.resume.set()
            if process.poll() is None:
                process.kill()
                process.communicate(timeout=10)

    def test_corrupt_registered_engine_is_refused_without_overwrite(self):
        first = self.invoke()
        self.assertEqual(first.returncode, 0, first.stderr)
        engine = Path(first.stdout.decode().strip())
        engine.chmod(0o700)
        engine.write_bytes(b"corrupt")
        result = self.invoke(offline=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"corrupt", result.stderr)
        self.assertIn(str(engine).encode(), result.stderr)
        self.assertEqual(engine.read_bytes(), b"corrupt")
        self.assertEqual(self.asset_requests, 1)

    def test_case_distinct_prereleases_have_separate_cache_slots(self):
        first = self.invoke("0.8.5-beta.A")
        second = self.invoke("0.8.5-beta.a")
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertNotEqual(first.stdout, second.stdout)

    def test_restart_after_object_commit_recovers_without_redownload(self):
        first = self.invoke()
        self.assertEqual(first.returncode, 0, first.stderr)
        engine = Path(first.stdout.decode().strip())
        slot = next(self.cache.rglob("ready.properties")).parent
        (slot / "ready.properties").unlink()
        identifier = "12345678-1234-1234-1234-123456789abc"
        (slot / "pending.properties").write_text(
            "kind=empack-engine-download/1\ncandidate=private-" + identifier + "\n")
        (slot / ("metadata-" + identifier + ".tmp")).write_bytes(b"unfinished metadata")
        result = self.invoke()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(Path(result.stdout.decode().strip()), engine)
        self.assertEqual(self.asset_requests, 1)
        self.assertTrue((slot / "ready.properties").is_file())
        self.assertFalse((slot / "pending.properties").exists())
        self.assertFalse(list(slot.glob("metadata-*.tmp")))

    def test_missing_backing_is_not_silently_replaced(self):
        first = self.invoke()
        self.assertEqual(first.returncode, 0, first.stderr)
        engine = Path(first.stdout.decode().strip())
        shutil.rmtree(engine.parent)
        result = self.invoke()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"backing is missing", result.stderr)
        self.assertIn(b"0.8.5-beta", result.stderr)
        self.assertIn(str(engine.parent).encode(), result.stderr)
        self.assertEqual(self.asset_requests, 1)

    def test_cache_redirect_cannot_authorize_engine_execution(self):
        outside = self.root / "outside"
        outside.mkdir()
        marker = outside / "keep"
        marker.write_bytes(b"not cache data")
        if os.name == "nt":
            subprocess.run(["cmd", "/d", "/c", "mklink", "/J", str(self.cache), str(outside)],
                           check=True, capture_output=True)
        else:
            self.cache.symlink_to(outside, target_is_directory=True)
        result = self.invoke()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"must not traverse links or filesystem aliases", result.stderr)
        self.assertEqual(self.asset_requests, 0)
        self.assertEqual(marker.read_bytes(), b"not cache data")

    def test_shared_writable_cache_is_refused(self):
        classpath = os.pathsep.join([str(JAR), str(ROOT / "target/test-classes")])
        for flags, expected in [([], b"true"), (["DIRECTORY_INHERIT"], b"true"),
                                (["DIRECTORY_INHERIT", "INHERIT_ONLY"], b"false")]:
            observation = subprocess.run([JAVA, "-cp", classpath,
                "design.inherent.empack.bootstrap.FixtureMain", "effective-write", *flags],
                check=True, capture_output=True, timeout=20)
            self.assertEqual(observation.stdout.strip(), expected)
        initial = self.invoke(offline=True)
        self.assertNotEqual(initial.returncode, 0)
        self.assertIn(b"Requested engine is not cached", initial.stderr)
        self.assertEqual(self.asset_requests, 0)
        if os.name == "nt":
            # Use the well-known Everyone SID, not an English account name.
            # Only this disposable directory is changed; no elevation is needed.
            subprocess.run(["icacls", str(self.cache), "/grant", "*S-1-1-0:(OI)(CI)M"],
                           check=True, capture_output=True, timeout=10)
            expected = b"ACL admits a writer outside the user-home trust boundary"
        else:
            self.cache.chmod(0o777)
            expected = b"permits writes by another user"
        result = self.invoke()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(expected, result.stderr)
        self.assertEqual(self.asset_requests, 0)



class PrismWrapperTests(unittest.TestCase):
    """Launcher-binding repair; actual Windows process acceptance is separate."""

    tail = (' -Dfile.encoding=UTF-8 -jar "../.empack-tools/empack-bootstrap.jar"'
            ' --invocation-file "../.empack-tools/launch.json" --')
    macro = '"$INST_JAVA"' + tail
    selected_java = r'C:\Users\Michael\Prism Runtime Ω\bin\javaw.exe'

    def fixture(self, *arguments):
        classpath = os.pathsep.join([str(JAR), str(ROOT / "target/test-classes")])
        # Isolate Java repair semantics from the documented legacy JVM argv
        # decoding limit. Actual native command ingress is tested separately.
        with tempfile.TemporaryDirectory(prefix="empack-prism-input-") as temporary:
            record = Path(temporary) / "arguments.json"
            record.write_text(json.dumps(arguments, ensure_ascii=False), encoding="utf-8")
            return subprocess.run([JAVA, "-Dfile.encoding=UTF-8", "-cp", classpath,
                                   "design.inherent.empack.bootstrap.FixtureMain", "arguments-file", str(record)],
                                  capture_output=True, timeout=20)

    def config(self, wrapper=None, newline="\n"):
        return newline.join(["[General]", "ConfigVersion=1.2", "OverrideCommands=true",
                             "PreLaunchCommand=unchanged", "name=Workshop 日本",
                             'CustomValue=escaped\\"quote',
                             "MaxMemAlloc=8192", "WrapperCommand=" + json.dumps(
                                 self.macro if wrapper is None else wrapper, ensure_ascii=False),
                             "", "[UI]", r"mods_Page\Columns=AwABBA==",
                             r"resourcepacks_Page\Columns=AQI=", r"shaderpacks_Page\Columns=AgE=",
                             r"texturepacks_Page\Columns=BAI=", ""])

    def test_selected_path_is_literal_and_keeps_spaces_unicode_and_dollars(self):
        for path in [self.selected_java, r'\\server\Java share\bin\java.exe',
                     r'C:\Users\$USERNAME\${HOME}\$$\javaw.exe']:
            result = self.fixture("prism-wrapper-command", path)
            self.assertEqual(result.returncode, 0, result.stderr)
            rendered = result.stdout.decode().strip()
            expected = '"' + path.replace('\\', '/').replace('$', '$""') + '"' + self.tail
            self.assertEqual(rendered, expected)
        refused = self.fixture("prism-wrapper-command", "relative/java.exe")
        self.assertNotEqual(refused.returncode, 0)

    def test_repair_is_one_field_atomic_and_then_read_only(self):
        for newline in ["\n", "\r\n"]:
            with self.subTest(newline=repr(newline)), tempfile.TemporaryDirectory(prefix="empack-prism-repair-") as temporary:
                root = Path(temporary).resolve()
                config = root / "instance.cfg"
                before = self.config(newline=newline).encode()
                config.write_bytes(before)
                if os.name != "nt":
                    config.chmod(0o640)
                expected_command = '"' + self.selected_java.replace('\\', '/') + '"' + self.tail
                expected = before.replace(json.dumps(self.macro).encode(),
                                          json.dumps(expected_command, ensure_ascii=False).encode())
                result = self.fixture("prism-wrapper-repair", str(root), self.selected_java, "true")
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, b"true\n")
                self.assertEqual(config.read_bytes(), expected)
                if os.name != "nt":
                    self.assertEqual(config.stat().st_mode & 0o777, 0o640)
                identity = (config.stat().st_ino, config.stat().st_mtime_ns)
                repeated = self.fixture("prism-wrapper-repair", str(root), self.selected_java, "true")
                self.assertEqual(repeated.returncode, 0, repeated.stderr)
                self.assertEqual(repeated.stdout, b"false\n")
                self.assertEqual((config.stat().st_ino, config.stat().st_mtime_ns), identity)
                self.assertEqual(sorted(p.name for p in root.iterdir()), ["instance.cfg"])

    def test_selected_java_change_and_cross_platform_move_keep_managed_binding(self):
        with tempfile.TemporaryDirectory(prefix="empack-prism-move-") as temporary:
            root = Path(temporary).resolve()
            config = root / "instance.cfg"
            config.write_text(self.config(), encoding="utf-8")
            for java, windows in [(self.selected_java, "true"),
                                  (r'C:\New Java\bin\java.exe', "true"), ("unused", "false")]:
                result = self.fixture("prism-wrapper-repair", str(root), java, windows)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, b"true\n")
            self.assertEqual(config.read_text(encoding="utf-8"), self.config())

    def test_custom_or_ambiguous_config_is_unchanged(self):
        cases = [self.config("custom-wrapper --private-argument"),
                 self.config() + 'WrapperCommand="other"\n',
                 self.config().replace("WrapperCommand=", "%57rapperCommand="),
                 self.config().replace("OverrideCommands=true", "OverrideCommands=false"),
                 self.config().replace("ConfigVersion=1.2", "ConfigVersion=9"),
                 self.config() + '[Other]\nwrappercommand="shadow"\n',
                 self.config() + 'Note="unclosed\n', self.config() + '# ambiguous comment\n']
        for index, text in enumerate(cases):
            with self.subTest(case=index), tempfile.TemporaryDirectory(prefix="empack-prism-refusal-") as temporary:
                root = Path(temporary).resolve()
                config = root / "instance.cfg"
                before = text.encode()
                config.write_bytes(before)
                result = self.fixture("prism-wrapper-repair", str(root), self.selected_java, "true")
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(config.read_bytes(), before)
                self.assertEqual(sorted(p.name for p in root.iterdir()), ["instance.cfg"])

    def test_existing_shared_managed_ini_fixtures_keep_their_admission(self):
        cases = json.loads((ROOT.parent / "crates/empack-lib/src/engine/build/client/fixtures.json").read_text())
        for case in cases:
            with self.subTest(case=case["name"]), tempfile.TemporaryDirectory(prefix="empack-prism-grammar-") as temporary:
                root = Path(temporary).resolve()
                config = root / "instance.cfg"
                before = case["configuration"].replace("@PREPARE@", json.dumps("unchanged")).replace(
                    "@WRAPPER@", json.dumps(self.macro)).encode()
                config.write_bytes(before)
                result = self.fixture("prism-wrapper-repair", str(root), self.selected_java, "true")
                self.assertEqual(result.returncode == 0, case["accepted"], result.stderr)
                if not case["accepted"]:
                    self.assertEqual(config.read_bytes(), before)

    def test_filesystem_diagnostic_keeps_failure_kind_when_os_reason_is_absent(self):
        result = self.fixture("filesystem-diagnostic")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(b"FileAlreadyExistsException", result.stdout)
        self.assertIn(b"source -> destination", result.stdout)

    def test_invalid_settings_and_preexisting_cancellation_preserve_the_original(self):
        for data, mode in [(b"\xff", "prism-wrapper-repair"),
                           (b"x" * (1024 * 1024 + 1), "prism-wrapper-repair"),
                           (self.config().encode(), "prism-wrapper-cancelled")]:
            with self.subTest(mode=mode, length=len(data)), tempfile.TemporaryDirectory(prefix="empack-prism-invalid-") as temporary:
                root = Path(temporary).resolve()
                config = root / "instance.cfg"
                config.write_bytes(data)
                result = self.fixture(mode, str(root), self.selected_java, "true")
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(config.read_bytes(), data)
                self.assertEqual(sorted(p.name for p in root.iterdir()), ["instance.cfg"])

    @unittest.skipIf(os.name == "nt", "Creating Windows symlinks may require privileges; this case changes none")
    def test_linked_settings_are_refused_without_touching_the_target(self):
        with tempfile.TemporaryDirectory(prefix="empack-prism-link-") as temporary:
            root = Path(temporary).resolve()
            target = root / "original.cfg"
            before = self.config().encode()
            target.write_bytes(before)
            (root / "instance.cfg").symlink_to(target.name)
            result = self.fixture("prism-wrapper-repair", str(root), self.selected_java, "true")
            self.assertNotEqual(result.returncode, 0)
            self.assertTrue((root / "instance.cfg").is_symlink())
            self.assertEqual(target.read_bytes(), before)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, default=JAR)
    parser.add_argument("--java", default=JAVA)
    args, extra = parser.parse_known_args()
    JAR, JAVA = args.jar.resolve(), args.java
    unittest.main(argv=[__file__, *extra])
