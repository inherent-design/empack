#!/usr/bin/env python3
"""Execute the packaged bootstrap through pinned Prism command/INI code and Qt processes.

This is a native headless consumer-boundary regression, not graphical launcher,
licensed game startup, or Windows desktop acceptance.
"""
import argparse
import base64
from datetime import datetime, timezone
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import platform
import re
import shutil
import struct
import subprocess
import tempfile

from verification.consumer import PRISM_COMMIT, require_supported_qt
from verification.bootstrap import admit
from verification.release_inputs import source_provenance

ROOT = Path(__file__).resolve().parents[1]


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def checked(command, **kwargs):
    return subprocess.check_output(command, timeout=60, **kwargs)


def decode_arguments(data):
    count, = struct.unpack_from(">I", data)
    offset, arguments = 4, []
    for _ in range(count):
        length, = struct.unpack_from(">I", data, offset)
        offset += 4
        arguments.append(data[offset:offset + length].decode())
        offset += length
    if offset != len(data):
        raise ValueError("Unexpected bytes after delegated runtime arguments")
    return arguments


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prism-source", type=Path, required=True)
    parser.add_argument("--qmake", default="qmake")
    parser.add_argument("--java", default="java")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--release-inputs", type=Path,
                        help="Admit only the recorded workspace version stamp from a clean release source")
    args = parser.parse_args()
    release_inputs = json.loads(args.release_inputs.read_text(encoding="utf-8")) if args.release_inputs else None
    provenance = source_provenance(ROOT, release_inputs)
    source = args.prism_source.resolve()
    if (checked(["git", "-C", str(source), "rev-parse", "HEAD"]).decode().strip() != PRISM_COMMIT
            or checked(["git", "-C", str(source), "status", "--porcelain"]).strip()):
        raise ValueError("A clean, pinned Prism 11.1.1 source checkout is required")
    java = Path(shutil.which(args.java) or args.java).resolve(strict=True)
    qmake = shutil.which(args.qmake)
    if not qmake:
        raise ValueError("A supported Qt qmake is required")
    require_supported_qt(checked([qmake, "-query", "QT_VERSION"]).decode().strip())
    builder = load("prism_config", ROOT / "scripts/check-prism-config.py")
    fixtures = load("bootstrap_fixtures", ROOT / "bootstrap/tests/test_bootstrap.py")
    fixtures.JAVA = str(java)
    jar = ROOT / "bootstrap/target/empack-bootstrap.jar"
    bootstrap = admit(ROOT)
    inputs = {name: hashlib.sha256((ROOT / name).read_bytes()).hexdigest() for name in (
        "scripts/check-prism-bootstrap.py", "scripts/check-prism-config.py",
        "scripts/consumer/prism-config-probe.cpp", "bootstrap/tests/test_bootstrap.py",
        "bootstrap/tests/fixtures/engine.rs",
        "crates/empack/src/bootstrap_arguments.rs",
        "scripts/verification/bootstrap.py", "scripts/verification/consumer.py",
        "scripts/verification/evidence.py",
        "scripts/verification/release_inputs.py",
        "bootstrap/src/test/java/design/inherent/empack/bootstrap/FixtureMain.java")}
    tail = fixtures.PrismWrapperTests.tail
    macro = fixtures.PrismWrapperTests.macro
    observations = []
    windows = os.name == "nt"
    with tempfile.TemporaryDirectory(prefix="empack Prism boundary ") as temporary:
        work = Path(temporary).resolve()
        build = work / "probe"
        build.mkdir()
        probe, expansion_sha, json_sha = builder.build_probe(source, build, qmake)

        def observe(mode, command, environment=None, runtime=None, cwd=None):
            argv = [str(probe), mode, str(command), json.dumps(environment or {})]
            if mode != "--command":
                argv += [json.dumps(runtime or []), str(cwd)]
            return json.loads(checked(argv))

        def fixture(mode, *arguments):
            result = fixtures.PrismWrapperTests().fixture(mode, *arguments)
            if result.returncode:
                raise RuntimeError(result.stderr.decode(errors="replace"))
            return result.stdout

        # The exact reported failure and forward-slash correction run through
        # upstream expansion and splitting, even on non-Windows hosts.
        for path in [r"C:\Users\Michael\java-runtime-delta\bin\javaw.exe",
                     r"C:\Java Runtime Ω\日本\bin\javaw.exe",
                     r"\\server\Java share\bin\java.exe",
                     r"C:\Users\$USERNAME\${HOME}\$$\javaw.exe"]:
            original = observe("--command", macro, {"INST_JAVA": path})
            assert original["arguments"][0] != path, original
            command = fixture("prism-wrapper-command", path).decode().strip()
            corrected = observe("--command", command, {"USERNAME": "must-not-expand", "HOME": "wrong"})
            assert corrected["arguments"] == [path.replace("\\", "/"), "-Dfile.encoding=UTF-8",
                                               "-jar", "../.empack-tools/empack-bootstrap.jar",
                                               "--invocation-file", "../.empack-tools/launch.json", "--"], corrected
            observations.append({"case": "windows-path-expansion", "original": original,
                                 "corrected": corrected})

        root = work / "instance 日本"
        game, tools = root / ".minecraft", root / ".empack-tools"
        game.mkdir(parents=True)
        tools.mkdir()
        shutil.copyfile(jar, tools / jar.name)
        # This fixture is explicitly a native argv/exit boundary, not a pack engine.
        engine = fixtures.native_engine()
        local = tools / ("empack.exe" if windows else "empack")
        shutil.copyfile(engine, local)
        local.chmod(0o700)
        invocation = {"schema": "empack-bootstrap-invocation/1", "engine_version": "0.8.5-beta",
                      "arguments": ["--fixture-argv", "Static metadata Ω 日本"], "append_arguments": True}
        (tools / "launch.json").write_text(json.dumps(invocation), encoding="utf-8")
        config = root / "instance.cfg"
        configuration = fixtures.PrismWrapperTests().config().replace("ConfigVersion=1.2", "ConfigVersion=1.3")
        preparation = '"$INST_JAVA"' + tail.replace("launch.json", "prepare.json").removesuffix(" --")
        preparation += " --repair-prism-wrapper"
        configuration = configuration.replace("PreLaunchCommand=unchanged", "PreLaunchCommand=" + json.dumps(preparation))
        config.write_text(configuration, encoding="utf-8")
        # Launcher settings are commonly saved between import and preparation.
        # Exercise the actual upstream QSettings writer, not just our exporter.
        checked([str(probe), "--resave", str(config)])
        saved_configuration = config.read_bytes()
        for key in (rb"mods_Page\Columns", rb"resourcepacks_Page\Columns",
                    rb"shaderpacks_Page\Columns", rb"texturepacks_Page\Columns"):
            assert key + b"=" in saved_configuration, key

        def unrelated_settings(data):
            masked, count = re.subn(rb"(?m)^WrapperCommand=[^\r\n]*", b"WrapperCommand=<managed>", data)
            assert count == 1, "Expected one managed wrapper value"
            return masked
        environment = {"INST_JAVA": str(java), "EMPACK_FIXTURE_VERSION": "0.8.5-beta"}
        preparation_record = dict(invocation, arguments=["--workdir", ".", "--yes", "instance", "ensure",
            ".minecraft/.empack-consumer/release.json", "--sha256", "0" * 64, "--layout", "prism", "--side", "client"],
            append_arguments=False)
        (tools / "prepare.json").write_text(json.dumps(preparation_record), encoding="utf-8")
        preparation_receipt = work / "native-preparation.txt"
        environment["EMPACK_FIXTURE_PREPARATION_RECEIPT"] = str(preparation_receipt)
        if windows:
            # The actual Java executable selected on this Windows runner; the
            # serialized command is read by Prism's own INIFile before execution.
            first = observe("--prepare", config, environment, cwd=game)
            assert first["started"] and first["normal_exit"] and first["exit_code"] == 3, first
            assert not preparation_receipt.exists()
            assert b"Launch this instance again" in base64.b64decode(first["stderr"]), first
            observations.append({"case": "native-windows-repair-before-preparation", "result": first})
            reloaded = json.loads(checked([str(probe), str(config)]))
            assert reloaded["wrapper"] == fixture("prism-wrapper-command", str(java)).decode().strip()
            observations.append({"case": "native-windows-repair-and-reload", "settings": reloaded})
        before_prepare = config.read_bytes()
        assert unrelated_settings(before_prepare) == unrelated_settings(saved_configuration), "Repair changed unrelated saved settings"
        repeat = observe("--prepare", config, environment, cwd=game)
        assert repeat["started"] and repeat["normal_exit"] and repeat["exit_code"] == 0, repeat
        assert preparation_receipt.read_text() == "native preparation fixture invoked\n"
        assert config.read_bytes() == before_prepare
        observations.append({"case": "preparation-delegation-after-reload", "result": repeat})
        # Static Unicode travels through the production UTF-8 invocation file.
        # Arbitrary legacy JVM dynamic-Unicode ingress remains a documented
        # external limit; this required argv/exit regression does not relabel it.
        dynamic = [str(java), "-Dwindow.title=Workshop", "space value", "", "C:\\literal\\tail\\",
                   'quoted"value', "${HOME}", "--credential-fixture"]
        for attempt in range(2):
            result = observe("--run", config, environment, dynamic, game)
            assert result["resolved"], result  # LauncherPartLaunch refuses an unresolved executable before starting it.
            assert result["started"] and result["normal_exit"] and result["exit_code"] == 7, result
            assert decode_arguments(base64.b64decode(result["stdout"])) == invocation["arguments"][1:] + dynamic, result
            assert b"fixture returned 7" in base64.b64decode(result["stderr"]), result
            observations.append({"case": "packaged-wrapper-process", "attempt": attempt, "result": result})
        assert not (game / "mods").exists()
        if (source_provenance(ROOT, release_inputs) != provenance or admit(ROOT) != bootstrap or any(hashlib.sha256((ROOT / name).read_bytes()).hexdigest() != digest
                                           for name, digest in inputs.items())
                or checked(["git", "-C", str(source), "status", "--porcelain"]).strip()):
            raise ValueError("Bootstrap or consumer inputs changed during execution")
        result = {"schema": 1, "status": "PASS", "kind": "prism-bootstrap-boundary",
                  "source_revision": checked(["git", "-C", str(ROOT), "rev-parse", "HEAD"]).decode().strip(),
                  "source_dirty": bool(provenance["changed_paths"]), "source_provenance": provenance,
                  "created_at": datetime.now(timezone.utc).isoformat(), "platform": platform.platform(),
                  "prism_commit": PRISM_COMMIT, "environment": observe_environment(probe),
                  "java": checked([str(java), "-version"], stderr=subprocess.STDOUT).decode().strip(),
                  "jar_sha256": hashlib.sha256(jar.read_bytes()).hexdigest(),
                  "inputs": inputs, "bootstrap_version": bootstrap["version"],
                  "probe_sha256": hashlib.sha256(probe.read_bytes()).hexdigest(),
                  "expansion_sha256": expansion_sha, "json_helpers_sha256": json_sha,
                  "observations": observations,
                  "graphical_launcher_tested": False, "game_startup_tested": False}
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    fixtures.tearDownModule()
    return 0


def observe_environment(probe):
    return json.loads(checked([str(probe), "--environment"]))


if __name__ == "__main__":
    raise SystemExit(main())
