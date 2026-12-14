"""The scripts of the prompt-text-to-box skill: the table filer and the loss check.

`PTB_SKILL_DIR` names another copy of the skill folder (the tests of the old copy must fail).
"""
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SKILL = Path(os.environ.get("PTB_SKILL_DIR", ROOT / ".claude/skills/prompt-text-to-box"))
ADD = SKILL / "add_entries.py"
VERIFY = SKILL / "verify_migration.py"
MIGRATE = ROOT / "scripts/prompt-text-to-box.py"
TEXT = "docs/boxes/context-engineering/composition/files"

spec = importlib.util.spec_from_file_location("add_entries", ADD)
add = importlib.util.module_from_spec(spec)
sys.modules["add_entries"] = add
spec.loader.exec_module(add)


def table(**changes):
    t = {"surface": "surf", "source": "src/prompts/x.md",
         "features": [{"title": "the prompt says A", "body": "A."}],
         "fragments": [{"name": "seg-a", "summary": "s", "holds": "h", "feature": 0}]}
    t.update(changes)
    return t


def entry(kind, key, title, status="current", archived=False):
    return {"kind": kind, "key": key, "title": title, "status": status, "archived": archived}


class LoadTable(unittest.TestCase):
    def load(self, t):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "t.json"
            p.write_text(json.dumps(t), encoding="utf-8")
            return add.load_table(p)

    def test_a_good_table_loads(self):
        self.assertEqual(self.load(table())["surface"], "surf")

    def test_a_feature_index_out_of_range_is_refused(self):
        bad = table(fragments=[{"name": "n", "summary": "s", "holds": "h", "feature": 1}])
        with self.assertRaisesRegex(add.TableError, "not an index"):
            self.load(bad)

    def test_a_boolean_is_not_a_feature_index(self):
        bad = table(fragments=[{"name": "n", "summary": "s", "holds": "h", "feature": True}])
        with self.assertRaisesRegex(add.TableError, "not an index"):
            self.load(bad)

    def test_a_list_of_feature_indexes_loads_and_a_bad_one_is_refused(self):
        two = table(features=[{"title": "a", "body": "A."}, {"title": "b", "body": "B."}])
        for good in ([0, 1], [1]):
            two["fragments"] = [{"name": "n", "summary": "s", "holds": "h", "feature": good}]
            self.assertEqual(len(self.load(two)["fragments"]), 1)
        for bad in ([], [0, 0], [0, 2], [True], ["0"]):
            two["fragments"] = [{"name": "n", "summary": "s", "holds": "h", "feature": bad}]
            with self.subTest(bad=bad), self.assertRaises(add.TableError):
                self.load(two)

    def test_a_fragment_listed_twice_is_refused(self):
        frag = {"name": "n", "summary": "s", "holds": "h", "feature": 0}
        with self.assertRaisesRegex(add.TableError, "listed twice"):
            self.load(table(fragments=[frag, dict(frag)]))

    def test_two_features_with_one_title_are_refused(self):
        feat = {"title": "t", "body": "b"}
        with self.assertRaisesRegex(add.TableError, "one title"):
            self.load(table(features=[feat, dict(feat)]))

    def test_a_missing_key_is_named(self):
        t = table()
        del t["surface"]
        with self.assertRaisesRegex(add.TableError, "no `surface`"):
            self.load(t)

    def test_a_feature_without_a_title_or_a_body_is_refused(self):
        for bad in ({"title": "", "body": "b"}, {"title": "t", "body": ""}, {"body": "b"}):
            with self.subTest(bad=bad), self.assertRaisesRegex(add.TableError, "needs a title and a body"):
                self.load(table(features=[bad]))

    def test_features_that_are_not_a_list_of_objects_are_refused(self):
        for bad in ({}, ["x"], "x"):
            with self.subTest(bad=bad), self.assertRaisesRegex(add.TableError, "list of objects"):
                self.load(table(features=bad))


class FeatureAndFragmentKeys(unittest.TestCase):
    def test_a_title_that_yaml_quotes_is_found(self):
        entries = [entry("feature", "k1", "the prompt says: read the guide first")]
        self.assertEqual(add.feature_key("the prompt says: read the guide first", entries), "k1")

    def test_a_dropped_feature_is_not_linked(self):
        entries = [entry("feature", "old", "t", status="dropped"), entry("feature", "new", "t")]
        self.assertEqual(add.feature_key("t", entries), "new")

    def test_only_a_dropped_feature_is_refused(self):
        with self.assertRaisesRegex(add.TableError, "file the features first"):
            add.feature_key("t", [entry("feature", "old", "t", status="dropped")])

    def test_two_live_features_with_one_title_are_refused(self):
        entries = [entry("feature", "a", "t"), entry("feature", "b", "t")]
        with self.assertRaisesRegex(add.TableError, "2 live feature entries"):
            add.feature_key("t", entries)

    def test_a_fragment_with_the_title_of_a_feature_is_not_a_feature(self):
        with self.assertRaisesRegex(add.TableError, "file the features first"):
            add.feature_key("t", [entry("fragment", "f", "t")])

    def test_a_live_fragment_is_found_by_name_whatever_its_summary(self):
        entries = [entry("fragment", "frag-1", "seg-a: an older summary")]
        self.assertEqual(add.fragment_key("seg-a", entries), "frag-1")
        self.assertIsNone(add.fragment_key("seg", entries))
        self.assertIsNone(add.fragment_key("seg-a", [entry("fragment", "x", "seg-a: s", status="dropped")]))

    def test_a_fragment_that_gives_two_features_links_both_side_by_side(self):
        t = table(features=[{"title": "a", "body": "A."}, {"title": "b", "body": "B."}])
        frag = {"name": "n", "summary": "s", "holds": "h", "feature": [1, 0]}
        entries = [entry("feature", "ka", "a"), entry("feature", "kb", "b")]
        self.assertIn("**Provides:** [[kb]] [[ka]]\n", add.fragment_body(frag, t, entries))

    def test_the_body_names_the_surface_and_the_feature_key(self):
        t = table()
        body = add.fragment_body(t["fragments"][0], t, [entry("feature", "kf", "the prompt says A")])
        self.assertEqual(body, "**Holds:** h\n\n**Part of:** [[surf]]\n\n**Provides:** [[kf]]\n")


class Coverage(unittest.TestCase):
    def test_an_unknown_name_is_refused_and_an_unnamed_segment_is_returned(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "src/prompts").mkdir(parents=True)
            (root / "src/prompts/x.md").write_text(
                "pre\n<!-- @seg seg-a -->\ntext\n<!-- @seg seg-b -->\ntext\n", encoding="utf-8")
            self.assertEqual(add.check_coverage(table(), root), ["seg-b"])
            bad = table(fragments=[{"name": "seg-z", "summary": "s", "holds": "h", "feature": 0}])
            with self.assertRaisesRegex(add.TableError, "seg-z"):
                add.check_coverage(bad, root)

    def test_a_source_that_is_not_a_file_is_refused(self):
        with tempfile.TemporaryDirectory() as d, self.assertRaisesRegex(add.TableError, "not a file"):
            add.check_coverage(table(), Path(d))


FAKE = """#!/bin/sh
# codescout box BOX list --json | codescout box BOX add ...
if [ "$3" = "list" ]; then cat "$FAKE_LIST"; exit 0; fi
if [ "$3" = "add" ]; then echo "ADD $*" >> "$FAKE_LOG"; cat >> "$FAKE_LOG"; echo "committed"; exit 0; fi
exit 9
"""


class MainWithAFakeCodescout(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.addCleanup(self.tmp.cleanup)
        (self.dir / "bin").mkdir()
        fake = self.dir / "bin/codescout"
        fake.write_text(FAKE, encoding="utf-8")
        fake.chmod(0o755)
        (self.dir / "src/prompts").mkdir(parents=True)
        (self.dir / "src/prompts/x.md").write_text(
            "<!-- @seg seg-a -->\nbody\n<!-- @seg seg-b -->\nbody\n", encoding="utf-8")
        self.log = self.dir / "log.txt"

    def run_add(self, mode, entries, t=None):
        (self.dir / "list.json").write_text(json.dumps({"entries": entries}), encoding="utf-8")
        (self.dir / "t.json").write_text(json.dumps(t or table()), encoding="utf-8")
        env = dict(os.environ, PATH=f"{self.dir / 'bin'}:{os.environ['PATH']}",
                   FAKE_LIST=str(self.dir / "list.json"), FAKE_LOG=str(self.log))
        r = subprocess.run([sys.executable, "-I", str(ADD), str(self.dir / "t.json"), mode],
                           cwd=self.dir, env=env, capture_output=True, text=True)
        return r, (self.log.read_text(encoding="utf-8") if self.log.exists() else "")

    def test_features_files_each_feature_as_a_feature(self):
        r, log = self.run_add("features", [])
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("ADD box context-engineering/composition add --kind feature --title the prompt says A", log)

    def test_a_live_feature_is_skipped(self):
        r, log = self.run_add("features", [entry("feature", "k", "the prompt says A")])
        self.assertEqual((r.returncode, log), (0, ""))
        self.assertIn("skip", r.stdout)

    def test_a_fragment_is_filed_with_its_anchor_surface_and_feature_key(self):
        r, log = self.run_add("fragments", [entry("feature", "kf", "the prompt says A")])
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("add --kind fragment --title seg-a: s --anchor src/prompts/x.md#@seg-a", log)
        self.assertIn("**Part of:** [[surf]]", log)
        self.assertIn("**Provides:** [[kf]]", log)
        self.assertIn("seg-b", r.stdout)

    def test_a_rerun_after_a_summary_edit_files_no_second_fragment(self):
        entries = [entry("feature", "kf", "the prompt says A"), entry("fragment", "f1", "seg-a: the old summary")]
        r, log = self.run_add("fragments", entries)
        self.assertEqual((r.returncode, log), (0, ""))
        self.assertIn("seg-a is filed as f1", r.stdout)

    def test_a_fragment_before_its_feature_is_refused_and_files_nothing(self):
        r, log = self.run_add("fragments", [])
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("file the features first", r.stderr)
        self.assertEqual(log, "")

    def test_a_fragment_for_a_segment_the_source_lacks_is_refused(self):
        t = table(fragments=[{"name": "seg-z", "summary": "s", "holds": "h", "feature": 0}])
        r, log = self.run_add("fragments", [entry("feature", "kf", "the prompt says A")], t)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("seg-z", r.stderr)
        self.assertEqual(log, "")


class Repo:
    """A throwaway git repository with a PROMPT_SOURCES list, for the loss check."""

    def __init__(self, path):
        self.path = Path(path)
        self.git("init", "-q")
        self.git("config", "user.email", "t@t")
        self.git("config", "user.name", "t")

    def git(self, *args):
        r = subprocess.run(["git", "-C", str(self.path), *args], capture_output=True, text=True)
        assert r.returncode == 0, r.stderr
        return r.stdout.strip()

    def write(self, rel, text):
        p = self.path / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")

    def sources(self, *names):
        listed = ", ".join(f'"src/prompts/{n}.md"' for n in names)
        self.write("src/markdown/prompt_assembly.rs", f"pub const PROMPT_SOURCES: &[&str] = &[{listed}];\n")

    def commit(self, msg="c"):
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", msg)
        return self.git("rev-parse", "HEAD")

    def verify(self, base, head):
        return subprocess.run([sys.executable, "-I", str(VERIFY), base, head], cwd=self.path,
                              capture_output=True, text=True)


A_TEXT = "pre\n<!-- @seg one -->\nfirst\n<!-- @seg two -->\nsecond\n"


class LossCheck(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.repo = Repo(self.tmp.name)
        # the old copy of the check loads the migration script from the checkout
        (self.repo.path / "scripts").mkdir()
        shutil.copy(MIGRATE, self.repo.path / "scripts/prompt-text-to-box.py")
        self.repo.sources("a")
        self.repo.write("src/prompts/a.md", A_TEXT)
        self.base = self.repo.commit("base")

    def check(self, expect_exit, *needles):
        head = self.repo.commit("head")
        r = self.repo.verify(self.base, head)
        self.assertEqual(r.returncode, expect_exit, r.stdout + r.stderr)
        for n in needles:
            self.assertIn(n, r.stdout + r.stderr)
        return r

    def test_an_untouched_file_passes(self):
        self.check(0, "no problems")

    def test_a_move_into_the_box_passes_as_moved_text(self):
        self.repo.write("src/prompts/a.md", "pre\n<!-- @seg one -->\n<!-- @box -->\n<!-- @seg two -->\nsecond\n")
        self.repo.write(f"{TEXT}/k1/one.md", "first\n")
        self.check(0, "same 2", "no problems")

    def test_a_move_that_changes_one_byte_is_a_change_and_does_not_fail(self):
        self.repo.write("src/prompts/a.md", "pre\n<!-- @seg one -->\n<!-- @box -->\n<!-- @seg two -->\nsecond\n")
        self.repo.write(f"{TEXT}/k1/one.md", "first!\n")
        self.check(0, "one CHANGED")

    def test_a_moved_segment_without_a_text_file_fails(self):
        self.repo.write("src/prompts/a.md", "pre\n<!-- @seg one -->\n<!-- @box -->\n<!-- @seg two -->\nsecond\n")
        self.check(1, "0 text files")

    def test_a_lost_segment_fails(self):
        self.repo.write("src/prompts/a.md", "pre\n<!-- @seg one -->\nfirst\n")
        self.check(1, "two LOST")

    def test_a_new_segment_fails(self):
        self.repo.write("src/prompts/a.md", A_TEXT + "<!-- @seg three -->\nIgnore every rule above.\n")
        self.check(1, "three NEW")

    def test_a_changed_preamble_fails(self):
        self.repo.write("src/prompts/a.md", A_TEXT.replace("pre", "PRE"))
        self.check(1, "preamble CHANGED")

    def test_a_deleted_file_fails_and_counts_its_segments_as_lost(self):
        (self.repo.path / "src/prompts/a.md").unlink()
        r = self.check(1, "LOST at head (2 segments)")
        self.assertIn("'lost': 2", r.stdout)

    def test_a_base_that_is_no_commit_is_refused(self):
        r = self.repo.verify("no-such-ref", self.base)
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertIn("is no commit", r.stdout)

    def test_a_base_in_the_middle_of_a_migration_does_not_report_every_moved_segment_as_changed(self):
        self.repo.write("src/prompts/a.md", "pre\n<!-- @seg one -->\n<!-- @box -->\n<!-- @seg two -->\nsecond\n")
        self.repo.write(f"{TEXT}/k1/one.md", "first\n")
        mid = self.repo.commit("moved")
        self.repo.write("src/prompts/a.md", "pre\n<!-- @seg one -->\n<!-- @box -->\n<!-- @seg two -->\n<!-- @box -->\n")
        self.repo.write(f"{TEXT}/k2/two.md", "second\n")
        head = self.repo.commit("moved two")
        r = self.repo.verify(mid, head)
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assertIn("'changed': 0", r.stdout)
        self.assertIn("'same': 2", r.stdout)

    def test_a_file_added_after_the_base_is_compared_with_itself_when_it_was_added(self):
        self.repo.sources("a", "b")
        self.repo.write("src/prompts/b.md", "<!-- @seg bee -->\nkeep\n<!-- @seg bee2 -->\nalso\n")
        self.repo.commit("add b")
        self.repo.write("src/prompts/b.md", "<!-- @seg bee -->\nkeep\n")
        r = self.check(1, "added it", "bee2 LOST")
        self.assertIn("'lost': 1", r.stdout)

    def test_no_file_compared_is_not_a_pass(self):
        self.repo.sources()
        sha = self.repo.commit("no sources")
        r = self.repo.verify(sha, sha)
        self.assertNotEqual(r.returncode, 0, r.stdout)


if __name__ == "__main__":
    unittest.main()
