"""scripts/prompt-text-to-box.py against a temp checkout and a fake `codescout` on PATH.

The fake answers `box context-engineering/composition list --json` from a fixture, and on
`edit KEY --attach F` copies F into `files/KEY/` of the checkout (its working directory), as the
real verb does. It records every argv.
"""
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "prompt-text-to-box.py"
FILES = "docs/boxes/context-engineering/composition/files"
FAKE = """#!{python}
import json, os, shutil, sys
from pathlib import Path
argv = sys.argv[1:]
with open(os.environ["FAKE_LOG"], "a") as log:
    log.write(json.dumps(argv) + "\\n")
with open(os.environ["FAKE_LOG"] + ".cwd", "a") as log:
    log.write(os.getcwd() + "\\n")
if argv[2] == "list":
    print(open(os.environ["FAKE_LIST"]).read())
elif argv[2] == "edit" and "--attach" in argv:
    src = Path(argv[argv.index("--attach") + 1])
    dest = Path.cwd() / "{files}" / argv[3]
    dest.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dest / src.name)
    print("git add ...")
else:
    sys.exit("unexpected argv")
"""
ASSEMBLY = 'pub const PROMPT_SOURCES: &[&str] = &[\n    "src/prompts/one.md",\n    "src/prompts/two.md",\n];\n'


def entry(key, title, status="current", kind="fragment"):
    return {"key": key, "title": title, "status": status, "kind": kind, "archived": False}


class PromptTextToBoxTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        base = Path(tmp.name)
        self.root = base / "repo"
        (self.root / "src/markdown").mkdir(parents=True)
        (self.root / "src/prompts").mkdir()
        (self.root / "src/markdown/prompt_assembly.rs").write_text(ASSEMBLY)
        bin_dir = base / "bin"
        bin_dir.mkdir()
        fake = bin_dir / "codescout"
        fake.write_text(FAKE.format(python=sys.executable, files=FILES))
        fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
        self.log = base / "argv.log"
        self.listing = base / "list.json"
        self.env = {**os.environ, "PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}",
                    "FAKE_LOG": str(self.log), "FAKE_LIST": str(self.listing)}
        self.fragments("a", "b")

    def fragments(self, *names):
        self.entries(*[entry(f"k-{n}", f"{n}: the {n} text") for n in names])

    def entries(self, *entries):
        self.listing.write_text(json.dumps({"shown": True, "entries": list(entries)}))

    def source(self, rel, data):
        (self.root / rel).write_bytes(data)

    def read(self, rel):
        return (self.root / rel).read_bytes()

    def run_script(self, *args, cwd=None):
        return subprocess.run([sys.executable, str(SCRIPT), "--root", str(self.root), *args],
                              cwd=cwd or self.root, env=self.env, capture_output=True, text=True, timeout=30)

    def calls(self):
        return [json.loads(l) for l in self.log.read_text().splitlines()] if self.log.exists() else []

    def edits(self):
        return [c for c in self.calls() if c[2] == "edit"]

    def snapshot(self):
        return {str(p): p.read_bytes() for p in self.root.rglob("*") if p.is_file()}

    def test_a_segment_moves_and_its_body_becomes_the_box_line(self):
        self.source("src/prompts/one.md", b"head\n<!-- @seg a -->\nfirst\n\nsecond  \n<!-- @seg b -->\nkeep\n")
        self.source("src/prompts/two.md", b"")
        r = self.run_script("a")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.read("src/prompts/one.md"),
                         b"head\n<!-- @seg a -->\n<!-- @box -->\n<!-- @seg b -->\nkeep\n")
        self.assertEqual(self.read(f"{FILES}/k-a/a.md"), b"first\n\nsecond  \n")
        self.assertEqual(self.edits()[0][:4], ["box", "context-engineering/composition", "edit", "k-a"])
        self.assertIn("reaffirm k-a --anchor " + f"{FILES}/k-a/a.md", r.stdout)
        self.assertIn("src/prompts/one.md", r.stdout)

    def test_a_last_segment_without_newline_keeps_its_bytes(self):
        self.source("src/prompts/one.md", b"<!-- @seg a -->\nx\n")
        self.source("src/prompts/two.md", b"<!-- @seg b -->\nlast line, no newline")
        r = self.run_script("b")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.read(f"{FILES}/k-b/b.md"), b"last line, no newline")
        self.assertEqual(self.read("src/prompts/two.md"), b"<!-- @seg b -->\n<!-- @box -->\n")

    def test_crlf_bodies_move_byte_for_byte_and_the_box_line_takes_crlf(self):
        self.source("src/prompts/one.md", b"<!-- @seg a -->\r\nx\r\ny\r\n<!-- @end -->\r\n")
        self.source("src/prompts/two.md", b"")
        self.assertEqual(self.run_script("a").returncode, 0)
        self.assertEqual(self.read(f"{FILES}/k-a/a.md"), b"x\r\ny\r\n")
        self.assertEqual(self.read("src/prompts/one.md"),
                         b"<!-- @seg a -->\r\n<!-- @box -->\r\n<!-- @end -->\r\n")

    def test_the_title_prefix_needs_the_colon(self):
        self.entries(entry("k-run", "iron-law-run-command: the run text"),
                     entry("k-law", "iron-law: the law text"))
        self.source("src/prompts/one.md", b"<!-- @seg iron-law -->\nlaw\n")
        self.source("src/prompts/two.md", b"")
        r = self.run_script("iron-law")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual([e[3] for e in self.edits()], ["k-law"])

    def test_a_name_that_is_already_box_is_refused_and_nothing_is_written(self):
        self.source("src/prompts/one.md", b"<!-- @seg a -->\n<!-- @box -->\n")
        self.source("src/prompts/two.md", b"<!-- @seg b -->\ntext\n")
        before = self.snapshot()
        r = self.run_script("b", "a")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("already", r.stderr)
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.edits(), [])

    def test_a_dead_or_missing_or_doubled_fragment_is_refused_writing_nothing(self):
        self.source("src/prompts/one.md", b"<!-- @seg a -->\ntext\n")
        self.source("src/prompts/two.md", b"")
        before = self.snapshot()
        cases = {"none": [], "dead": [entry("k1", "a: x", status="superseded")],
                 "two": [entry("k1", "a: x"), entry("k2", "a: y")],
                 "not a fragment": [entry("k1", "a: x", kind="feature")]}
        for label, entries in cases.items():
            with self.subTest(label):
                self.entries(*entries)
                r = self.run_script("a")
                self.assertNotEqual(r.returncode, 0)
                self.assertEqual(self.snapshot(), before)
                self.assertEqual(self.edits(), [])

    def test_a_name_with_zero_or_two_sources_is_refused_writing_nothing(self):
        self.source("src/prompts/one.md", b"<!-- @seg a -->\ntext\n<!-- @seg dup -->\n1\n")
        self.source("src/prompts/two.md", b"<!-- @seg dup -->\n2\n")
        self.fragments("a", "dup", "ghost")
        before = self.snapshot()
        for name in ("dup", "ghost"):
            with self.subTest(name):
                r = self.run_script("a", name)
                self.assertNotEqual(r.returncode, 0)
                self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.edits(), [])

    def test_codescout_runs_in_the_root_whatever_the_callers_directory(self):
        self.source("src/prompts/one.md", b"<!-- @seg a -->\nabc\n")
        self.source("src/prompts/two.md", b"")
        elsewhere = self.root.parent / "elsewhere"
        elsewhere.mkdir()
        r = self.run_script("a", cwd=elsewhere)
        self.assertEqual(r.returncode, 0, r.stderr)
        cwds = Path(str(self.log) + ".cwd").read_text().splitlines()
        self.assertEqual([c.split("/")[-1] for c in cwds], ["repo"] * 2)  # the list and the attach
        self.assertEqual({os.path.realpath(c) for c in cwds}, {os.path.realpath(self.root)})
        self.assertEqual(self.read(f"{FILES}/k-a/a.md"), b"abc\n")
        self.assertFalse((elsewhere / "docs").exists())

    def test_two_names_in_one_file_both_move(self):
        self.source("src/prompts/one.md", b"<!-- @seg a -->\nAA\n<!-- @seg b -->\nBB\n")
        self.source("src/prompts/two.md", b"")
        r = self.run_script("a", "b")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.read("src/prompts/one.md"),
                         b"<!-- @seg a -->\n<!-- @box -->\n<!-- @seg b -->\n<!-- @box -->\n")
        self.assertEqual(self.read(f"{FILES}/k-b/b.md"), b"BB\n")

    def test_a_dry_run_names_what_it_would_do_and_writes_nothing(self):
        self.source("src/prompts/one.md", b"<!-- @seg a -->\nabc\n")
        self.source("src/prompts/two.md", b"")
        before = self.snapshot()
        r = self.run_script("--dry-run", "a")
        self.assertEqual(r.returncode, 0, r.stderr)
        for text in ("src/prompts/one.md", "4 bytes", "k-a", "edit k-a --attach"):
            self.assertIn(text, r.stdout)
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.edits(), [])

    def test_the_source_list_comes_from_the_assembly_file(self):
        self.source("src/prompts/one.md", b"")
        self.source("src/prompts/two.md", b"<!-- @seg b -->\nx\n")
        (self.root / "src/prompts/three.md").write_bytes(b"<!-- @seg a -->\nx\n")
        r = self.run_script("a")
        self.assertNotEqual(r.returncode, 0)


if __name__ == "__main__":
    unittest.main()
