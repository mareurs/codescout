"""A probe that lives in a box folder finds the repository root without help of its own path.

The probes sat in `scripts/`, one level under the root, and took the root as `parents[1]` of their
own file. A probe attached to an entry sits six levels down (`docs/boxes/<box>/probes/files/<key>/`),
so that formula points at the wrong directory and the probe reads another tree without an error.
This test copies each probe to a deep folder, as a move does, loads the copy and asks it for the
root. Mutation: put back `os.path.dirname(os.path.dirname(os.path.abspath(__file__)))`: the copy then
answers its own grandparent and every case fails.
"""

import contextlib
import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]

# (probe file, how the loaded module names the root it works from)
PROBES = [
    (
        "docs/boxes/quality/probes/files/2026-11-26-what-did-agents-do-with-native-read-grep-glob-write-edit-and/probe-native-tool-usage.py",
        lambda m: m._repo_root(),
    ),
    (
        "docs/boxes/quality/probes/files/2026-11-26-does-an-entry-grain-prefix-n-citation-belong-to-the-entry/probe_entry_attribution.py",
        lambda m: m.DEFAULT_ROOT,
    ),
    (
        "docs/boxes/quality/probes/files/2026-11-26-how-long-does-one-codescout-doc-process-take-when-the-cli/probe-cli-derived-timing.py",
        lambda m: m._repo_root(),
    ),
    (
        "docs/boxes/quality/probes/files/2026-11-26-do-the-published-start-lines-of-artifact-chunks-precede-the/probe-chunk-drift-by-root.py",
        lambda m: m.CODESCOUT,
    ),
    (
        "docs/boxes/quality/probes/files/2026-11-26-would-a-check-on-backticked-counts-in-the-clusters-ledger/probe-backticked-count.py",
        lambda m: m._hook_dir().parent,
    ),
    (
        "docs/boxes/quality/probes/files/2026-11-26-what-fraction-of-the-bug-files-of-a-defect-class-carry-a/probe-caveat-density.py",
        lambda m: m._hook_dir().parent,
    ),
]


def load_copy_in_deep_folder(rel: str, tmp: Path):
    deep = tmp / "docs/boxes/b/probes/files/2026-11-26-a-key"
    deep.mkdir(parents=True)
    copy = deep / Path(rel).name
    shutil.copyfile(REPO / rel, copy)
    name = "moved_" + copy.stem.replace("-", "_")
    spec = importlib.util.spec_from_file_location(name, copy)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    # A probe that loads the ledger hook runs its import-time `reconfigure` on the three streams,
    # which pytest's capture objects lack: hand it the real ones for the load.
    real = {"stdin": sys.__stdin__, "stdout": sys.__stdout__, "stderr": sys.__stderr__}
    with unittest.mock.patch.multiple(sys, **real):
        spec.loader.exec_module(mod)
    return mod


@contextlib.contextmanager
def working_in(path: Path):
    before = os.getcwd()
    os.chdir(path)
    try:
        yield
    finally:
        os.chdir(before)


class ProbeRootTest(unittest.TestCase):
    def test_the_root_comes_from_codescout_project_when_it_is_set(self):
        for rel, root_of in PROBES:
            with self.subTest(rel), tempfile.TemporaryDirectory() as t:
                env = {**os.environ, "CODESCOUT_PROJECT": str(REPO)}
                with unittest.mock.patch.dict(os.environ, env, clear=True):
                    mod = load_copy_in_deep_folder(rel, Path(t))
                self.assertEqual(Path(root_of(mod)).resolve(), REPO)

    def test_the_root_is_the_git_toplevel_of_the_working_directory_when_it_is_not(self):
        top = subprocess.run(
            ["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, cwd=REPO
        ).stdout.strip()
        for rel, root_of in PROBES:
            with self.subTest(rel), tempfile.TemporaryDirectory() as t:
                env = {k: v for k, v in os.environ.items() if k != "CODESCOUT_PROJECT"}
                with unittest.mock.patch.dict(os.environ, env, clear=True), working_in(REPO):
                    mod = load_copy_in_deep_folder(rel, Path(t))
                self.assertEqual(Path(root_of(mod)).resolve(), Path(top).resolve())


if __name__ == "__main__":
    unittest.main()
