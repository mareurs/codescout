#!/usr/bin/env python3
"""Run the light, dependency-heavy, or complete top-level Python test inventory."""
import argparse
import importlib.util
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from box_scripts_folders import scripts_folders  # noqa: E402

HEAVY_TESTS = frozenset({
    "tests/test_phase1b_step4.py",
    "tests/test_phase1b_step5.py",
    "tests/test_phase1b_training.py",
})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lane", choices=("light", "heavy", "all"), default="light")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1],
                        help="repository root (defaults to this script's repository)")
    args = parser.parse_args()
    root = args.root.resolve()
    # A verb's test lives beside its verb: `docs/boxes/<box>/<path...>/scripts/tests/test_<verb>.py`
    # (a collection, at any depth), `docs/boxes/<box>/scripts/tests/test_<verb>.py` for a verb of a
    # box, or `docs/boxes/scripts/tests/test_<verb>.py` for a root verb. A template bundle carries the test
    # of its verb too: `.codescout/box/templates/<name>/scripts/tests/test_<verb>.py`.
    boxes = root / "docs" / "boxes"
    candidates = [*(root / "tests").glob("test_*.py"),
                  *(test for folder in scripts_folders(boxes)
                    for test in (folder / "tests").glob("test_*.py")),
                  *(root / ".codescout" / "box" / "templates").glob("*/scripts/tests/test_*.py")]
    inventory = sorted(path.relative_to(root).as_posix() for path in candidates if path.is_file())
    missing = sorted(HEAVY_TESTS - set(inventory))
    if missing:
        print("Python test inventory is missing classified heavy files: " +
              ", ".join(missing), file=sys.stderr)
        return 2

    selected = [path for path in inventory
                if args.lane == "all" or (path in HEAVY_TESTS) == (args.lane == "heavy")]
    excluded = [path for path in inventory if path not in selected]
    print(f"Python lane: {args.lane}", flush=True)
    for label, paths in (("Selected", selected), ("Excluded", excluded)):
        print(f"{label} ({len(paths)} files):", flush=True)
        for path in paths:
            print(f"  {path}", flush=True)
    if not selected:
        print("No test files selected; refusing an empty Python lane.", file=sys.stderr)
        return 2

    modules = ["pytest"] if args.lane == "light" else ["pytest", "torch", "sklearn"]
    missing_modules = [module for module in modules if importlib.util.find_spec(module) is None]
    if missing_modules:
        requirements = root / ("requirements-python-light.txt" if args.lane == "light"
                               else "requirements-python-heavy.txt")
        print("Missing Python test dependencies: " + ", ".join(missing_modules) +
              f". Install with: {sys.executable} -m pip install -r {requirements}",
              file=sys.stderr)
        return 2
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    # `--import-mode=importlib` leaves `tests/` off `sys.path`, and some suites import their
    # siblings by name; two box tests named `test_check.py` need importlib mode to load at all.
    env["PYTHONPATH"] = os.pathsep.join(
        path for path in (str(root / "tests"), env.get("PYTHONPATH", "")) if path)
    return subprocess.run(
        [sys.executable, "-m", "pytest", "-p", "no:cacheprovider", "-q",
         "--import-mode=importlib", *selected],
        cwd=root, env=env,
    ).returncode


if __name__ == "__main__":
    raise SystemExit(main())
