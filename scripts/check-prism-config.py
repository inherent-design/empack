#!/usr/bin/env python3
"""Exercise shared managed-config fixtures with an unmodified Prism INIFile parser."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import platform
import re
import shutil
from pathlib import Path
import subprocess
import tempfile

from verification.consumer import (PRISM_COMMIT, PREPARE, WRAPPER, input_hashes,
                                   observation_failures, require_supported_qt)
ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "crates/empack-lib/src/engine/build/client/fixtures.json"


def checked(*args, **kwargs):
    kwargs.setdefault("timeout", 30)
    return subprocess.check_output(args, text=True, **kwargs).strip()


def qpath(path):
    value = Path(path).as_posix()
    if any(ch in value for ch in '\n\r"$'):
        raise ValueError("Probe paths cannot contain qmake metacharacters")
    return '"' + value + '"'


def build_probe(source, work, qmake):
    """Compile the pinned INI, expansion and splitting code without reimplementing them."""
    launch = (source / "launcher/launch/LaunchTask.cpp").read_text(encoding="utf-8")
    begin = launch.index("QString expandVariables(const QString& input, QProcessEnvironment dict)\n{")
    end = launch.index("\nQString LaunchTask::substituteVariables", begin)
    expansion = launch[begin:end]
    (work / "expansion.cpp").write_text(
        "#include <QString>\n#include <QProcessEnvironment>\n" + expansion, encoding="utf-8")
    # INIFile uses only these JSON conversions. Compile their exact upstream
    # bodies rather than depending on linker-specific removal of unrelated
    # Json.cpp filesystem helpers (which MSVC still requires to resolve).
    json_source = (source / "launcher/Json.cpp").read_text(encoding="utf-8")
    conversions = []
    for signature in ("QString fromStringList(const QStringList& list)",
                      "QString fromMap(const QVariantMap& map)"):
        start = json_source.index(signature + "\n{")
        end = json_source.index("\n}", start) + 2
        conversions.append(json_source[start:end])
    json_functions = "\n\n".join(conversions)
    (work / "json-support.cpp").write_text(
        '#include "Json.h"\nnamespace Json {\n' + json_functions + "\n}\n", encoding="utf-8")
    project = f"""QT = core network
CONFIG += console c++20 release
CONFIG -= app_bundle debug debug_and_release
DEFINES += QT_NO_DEBUG QT_WARN_DEPRECATED_UP_TO=0x060400 QT_DISABLE_DEPRECATED_UP_TO=0x060400
TEMPLATE = app
TARGET = prism-config-probe
INCLUDEPATH += {qpath(source / 'launcher')}
SOURCES += {qpath(ROOT / 'scripts/consumer/prism-config-probe.cpp')} {qpath(source / 'launcher/settings/INIFile.cpp')} {qpath(work / 'json-support.cpp')} {qpath(source / 'launcher/Commandline.cpp')} {qpath(work / 'expansion.cpp')}
unix:QMAKE_CXXFLAGS += -ffunction-sections -fdata-sections
macx:QMAKE_LFLAGS += -Wl,-dead_strip
unix:!macx:QMAKE_LFLAGS += -Wl,--gc-sections
"""
    (work / "probe.pro").write_text(project, encoding="utf-8")
    windows = platform.system() == "Windows"
    commands = ([qmake, "probe.pro"], ["nmake", "/NOLOGO"] if windows else ["make", "-j2"])
    for command in commands:
        result = subprocess.run(command, cwd=work, text=True, capture_output=True, timeout=180)
        if result.returncode:
            raise RuntimeError(result.stdout + result.stderr)
    executable = work / ("prism-config-probe.exe" if windows else "prism-config-probe")
    return executable, hashlib.sha256(expansion.encode()).hexdigest(), hashlib.sha256(json_functions.encode()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prism-source", type=Path, required=True)
    parser.add_argument("--qmake", default="qmake")
    args = parser.parse_args()
    qmake = shutil.which(args.qmake)
    if not qmake:
        raise ValueError(f"qmake not found: {args.qmake}")
    qt = checked(qmake, "-query", "QT_VERSION")
    require_supported_qt(qt)
    source = args.prism_source.resolve()
    commit = checked("git", "-C", str(source), "rev-parse", "HEAD")
    if commit != PRISM_COMMIT:
        raise ValueError(f"Expected Prism 11.1.1 source at {PRISM_COMMIT}; got {commit}")
    if checked("git", "-C", str(source), "status", "--porcelain"):
        raise ValueError("Prism source checkout must be clean")
    empack_commit = checked("git", "-C", str(ROOT), "rev-parse", "HEAD")
    empack_status = checked("git", "-C", str(ROOT), "status", "--porcelain")
    inputs = input_hashes()
    fixture_bytes = FIXTURES.read_bytes()
    with tempfile.TemporaryDirectory(prefix="empack-prism-parser-") as temporary:
        work = Path(temporary)
        probe, _, _ = build_probe(source, work, qmake)
        environment = json.loads(checked(str(probe), "--environment"))
        require_supported_qt(environment["qt_runtime"])
        if environment["cplusplus"] < 202002:
            raise ValueError("Pinned Prism source requires C++20")
        if environment["qt_compiled"] != qt or environment["qt_runtime"] != qt:
            raise ValueError(f"qmake/compiled/runtime Qt mismatch: {qt}, {environment}")
        build = dict(re.findall(r"^(CXX|CXXFLAGS|DEFINES|LFLAGS)\s*=\s*(.*)$",
                                (work / "Makefile").read_text(), re.MULTILINE))
        observations = []
        for index, case in enumerate(json.loads(fixture_bytes)):
            config = case["configuration"].replace("@PREPARE@", json.dumps(PREPARE)).replace("@WRAPPER@", json.dumps(WRAPPER))
            path = work / f"{index}.ini"
            path.write_bytes(config.encode("utf-8"))
            actual = json.loads(checked(str(probe), str(path)))
            observations.append({"fixture": case["name"], "supported": case["accepted"], "consumer": actual})
        if (checked("git", "-C", str(ROOT), "rev-parse", "HEAD") != empack_commit or
                checked("git", "-C", str(ROOT), "status", "--porcelain") != empack_status or
                input_hashes() != inputs or
                checked("git", "-C", str(source), "rev-parse", "HEAD") != commit or
                checked("git", "-C", str(source), "status", "--porcelain")):
            raise ValueError("Empack source changed during probe; rerun against a stable checkout")
        failures = observation_failures(json.loads(fixture_bytes), observations)
        print(json.dumps({"schema": 3, "kind": "prism-parser-observations",
                          "created_at": datetime.now(timezone.utc).isoformat(),
                          "status": "FAIL" if failures else "PASS", "inputs": inputs,
                          "probe_sha256": hashlib.sha256(probe.read_bytes()).hexdigest(),
                          "host_system": platform.system(),
                          "prism_commit": commit, "qt_version": qt,
                          "evidence_scope": "supported-dependency headless parser probe",
                          "empack_commit": empack_commit, "empack_dirty": bool(empack_status),
                          "fixture_sha256": hashlib.sha256(fixture_bytes).hexdigest(),
                          "platform": platform.platform(), "host_architecture": platform.machine(),
                          "environment": environment, "qmake": qmake,
                          "build_configuration": {"mode": "release", "cxx_standard": 20, **build},
                          "fixtures": observations, "gameplay_tested": False}, indent=2))
        return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
