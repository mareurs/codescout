"""The bundled scripts read and write UTF-8, whatever the locale is.

On Windows Python decodes with the ANSI code page unless a call names its encoding. A checkout in a folder such as
`ché` then had no root: git printed UTF-8 and the script looked for `chÃ©`.
"""
import ast
import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

BUNDLED = Path(__file__).resolve().parents[1] / "bundled"

# Linux has no code page, so a call that leaves the encoding open gets the one of Windows here.
ROOTS = """
import importlib.util, json, subprocess, sys
real = subprocess.run
def run(*a, **k):
    if (k.get("text") or k.get("universal_newlines")) and "encoding" not in k:
        k["encoding"] = "cp1252"
    return real(*a, **k)
subprocess.run = run
sys.path.insert(0, sys.argv[1])
spec = importlib.util.spec_from_file_location("file_provenance", sys.argv[1] + "/file-provenance.py")
m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
print(json.dumps([str(m.repo_root()), run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True).stdout.strip()]))
"""

# Runs a script as `python3 <script> -h` does, then prints what its streams are. A closed stream is None.
STREAMS = """
import runpy, sys
script, closed, sys.argv = sys.argv[1], sys.argv[2:], [sys.argv[1], "-h"]
sys.path.insert(0, script.rsplit("/", 1)[0])
before = [s.errors for s in (sys.stdin, sys.stdout, sys.stderr)]
if closed:
    sys.stderr = None
try:
    runpy.run_path(script, run_name="__main__")
except (SystemExit, ValueError):
    pass
streams = [s for s in (sys.stdin, sys.stdout, sys.stderr) if s is not None]
print(*(s.encoding for s in streams), [s.errors for s in streams] == before[:len(streams)])
"""


def reads_with_the_locale(tree):
    """The lines of the calls that open or decode text and name no encoding."""
    for call in (n for n in ast.walk(tree) if isinstance(n, ast.Call)):
        method = isinstance(call.func, ast.Attribute)
        name = call.func.attr if method else getattr(call.func, "id", "")
        if method and getattr(call.func.value, "id", "") == "os":
            continue
        given = {k.arg: k.value for k in call.keywords}
        at = 0 if method else 1
        mode = given.get("mode", call.args[at] if len(call.args) > at else None)
        text = name in ("read_text", "write_text") or "text" in given or "universal_newlines" in given
        if name == "open" and "b" not in str(getattr(mode, "value", "r")):
            text = True
        if text and "encoding" not in given:
            yield call.lineno


class Utf8(unittest.TestCase):
    def python(self, *argv, cwd=None, **env):
        clean = {k: v for k, v in os.environ.items() if k != "REPO_ROOT"}
        r = subprocess.run([sys.executable, "-c", *argv], cwd=cwd, env={**clean, **env}, capture_output=True, encoding="utf-8")
        self.assertEqual(r.returncode, 0, r.stderr)
        return r.stdout

    @unittest.skipIf(sys.platform == "win32", "simulates the code page of Windows")
    def test_a_checkout_in_a_non_ascii_folder_has_its_root(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp).resolve() / "ché"
            root.mkdir()
            subprocess.run(["git", "init", "-q", str(root)], check=True)
            got, control = json.loads(self.python(ROOTS, str(BUNDLED), cwd=root))
            self.assertNotEqual(Path(control).name, root.name, "control: a read that names no encoding garbles the folder")
            self.assertEqual(Path(got).name, root.name)

    @unittest.skipIf(sys.platform == "win32", "LC_ALL does not set the encoding on Windows")
    def test_the_streams_are_utf_8_and_keep_their_error_handler(self):
        ascii_locale = dict(PYTHONUTF8="0", PYTHONCOERCECLOCALE="0", LC_ALL="C")
        for name, reads_stdin in (("file-provenance.py", False), ("attribute-red.py", True), ("fmt_paths.py", True)):
            stdin = "utf-8" if reads_stdin else "ascii"
            with self.subTest(script=name):
                out = self.python(STREAMS, str(BUNDLED / name), **ascii_locale)
                self.assertEqual(out.splitlines()[-1].replace("ANSI_X3.4-1968", "ascii").replace("US-ASCII", "ascii"), f"{stdin} utf-8 utf-8 True")
            with self.subTest(script=name, stderr="closed"):
                self.assertTrue(self.python(STREAMS, str(BUNDLED / name), "closed", **ascii_locale).endswith("True\n"))

    def test_no_bundled_script_leaves_an_encoding_to_the_locale(self):
        found = [f"{p.name}:{line}" for p in sorted(BUNDLED.glob("*.py"))
                 for line in reads_with_the_locale(ast.parse(p.read_text(encoding="utf-8")))]
        self.assertEqual(found, [])

    def test_the_check_sees_each_form(self):
        bad = ["open(p)", "open(p, 'a')", "p.open()", "p.read_text()", "p.write_text(s)", "run(c, text=True)", "run(c, universal_newlines=True)"]
        good = ["open(p, 'rb')", "p.open('rb')", "open(p, encoding='utf-8')", "run(c)", "os.open(p, f)", "open(p, mode='wb')"]
        self.assertEqual([c for c in bad + good if list(reads_with_the_locale(ast.parse(c)))], bad)


if __name__ == "__main__":
    unittest.main()
