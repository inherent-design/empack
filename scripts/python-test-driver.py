#!/usr/bin/env python3
"""Fixed unittest worker for scripts/verify.py; no product is executed implicitly."""
import argparse
import json
from pathlib import Path
import platform
import sys
import unittest

from verification.evidence import write_json
from verification.python_tests import (BINDINGS, ROOT, ObservedResult, compare_inventory,
                                       load_suite, platform_outcomes)


def execute_suite(suite, inventory, classification, output, host):
    try:
        compare_inventory(inventory, classification)
    except ValueError as error:
        write_json(output / "events.json", [])
        write_json(output / "admission.json", dict(schema=1, qualification=False,
                   stage="classification", status="FAIL", reason=str(error)))
        print(f"Python test admission failed before execution: {error}", file=sys.stderr)
        return 1
    result = unittest.TextTestRunner(verbosity=2, resultclass=ObservedResult).run(suite)
    write_json(output / "events.json", result.events)
    _, status = platform_outcomes(inventory, result.events, classification, host)
    return 0 if status == "PASS" else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    suite, inventory = load_suite(ROOT / "scripts/tests")
    write_json(args.output / "inventory.json", inventory)
    classification = json.loads((ROOT / BINDINGS).read_text(encoding="utf-8"))
    host = {"Darwin": "macos", "Linux": "linux", "Windows": "windows"}[platform.system()]
    return execute_suite(suite, inventory, classification, args.output, host)


if __name__ == "__main__":
    raise SystemExit(main())
