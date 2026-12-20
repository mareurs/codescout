"""The S2 live measure keeps the rows of gone worktrees: the snapshot store and the root class.

Design: docs/superpowers/specs/2026-12-09-s2-measure-keeps-the-rows-of-gone-worktrees-design.md.
The script reads usage.db rows by `project_root`; a worktree that is gone used to drop its rows
without a count. Each test names the change that would make it fail: `root_class` testing the
prefix without the `/`, `load_snapshot` letting a corrupt file raise, `root_key` using only the
directory name, `save_snapshot` letting an `OSError` out.
"""

import importlib.util
import json
import sqlite3
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
SCRIPT = REPO / "docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py"

_spec = importlib.util.spec_from_file_location("s2_live_measure", SCRIPT)
m = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(m)


def make_root(base: Path, anchor: str = "src/a.py") -> Path:
    """A repository root with one collection `b/c` and one open entry `e` anchored at `anchor`."""
    coll = base / "docs/boxes/b/c"
    coll.mkdir(parents=True)
    (coll / "readme.md").write_text("---\nkind: collection\n---\n")
    (coll / "e.md").write_text(f"---\nstatus: open\nanchors:\n- {anchor}\n---\nbody\n")
    return base


class RootClassTests(unittest.TestCase):
    SNAP = {"taken": "2026-12-09", "anchors": {}, "created": {}}

    def test_root_class_live_snapshot_unjudged_other(self):
        with tempfile.TemporaryDirectory() as t:
            root = Path(t) / "r"
            root.mkdir()
            gone = root / ".worktrees/x"
            self.assertEqual(m.root_class(root, root, {root}, None), "live")
            self.assertEqual(m.root_class(gone, root, {root}, self.SNAP), "snapshot")
            self.assertEqual(m.root_class(gone, root, {root}, None), "unjudged")
            self.assertEqual(m.root_class(Path("/elsewhere/x"), root, {root}, None), "other")

    def test_root_class_separates_a_sibling_from_a_child(self):
        root = Path("/r")
        self.assertEqual(m.root_class(Path("/r-sibling/x"), root, {root}, None), "other")
        self.assertEqual(m.root_class(Path("/r/child"), root, {root}, None), "unjudged")

    def test_a_listed_root_whose_directory_is_gone_is_not_live(self):
        with tempfile.TemporaryDirectory() as t:
            root = Path(t) / "r"
            root.mkdir()
            gone = root / ".worktrees/pruned"
            self.assertEqual(m.root_class(gone, root, {root, gone}, None), "unjudged")


class SnapshotTests(unittest.TestCase):
    def test_snapshot_round_trip(self):
        with tempfile.TemporaryDirectory() as t:
            root = make_root(Path(t))
            self.assertIs(m.save_snapshot(root, root, "2026-12-09"), True)
            snap = m.load_snapshot(root, root)
            self.assertEqual(snap["anchors"], {"src/a.py": [["b/c", "e"]]})
            self.assertEqual(snap["taken"], "2026-12-09")
            self.assertIn("b/c\te", snap["created"])

    def test_two_homes_with_one_name_get_two_snapshot_files(self):
        self.assertNotEqual(m.root_key(Path("/a/wt")), m.root_key(Path("/b/wt")))
        self.assertEqual(len(m.root_key(Path("/a/wt"))), 16)

    def test_load_snapshot_ignores_a_corrupt_file(self):
        with tempfile.TemporaryDirectory() as t:
            root = make_root(Path(t))
            self.assertIsNone(m.load_snapshot(root, root))  # absent
            folder = root / m.SNAP_DIR
            folder.mkdir(parents=True)
            (folder / f"{m.root_key(root)}.json").write_text('{"taken":')
            self.assertIsNone(m.load_snapshot(root, root))
            (folder / f"{m.root_key(root)}.json").write_text(json.dumps({"taken": "d"}))
            self.assertIsNone(m.load_snapshot(root, root))  # lacks anchors and created

    def test_save_snapshot_returns_false_when_the_folder_cannot_be_made(self):
        with tempfile.TemporaryDirectory() as t:
            root = make_root(Path(t))
            (root / ".codescout").mkdir()
            (root / m.SNAP_DIR).write_text("a file where the folder should be")
            self.assertIs(m.save_snapshot(root, root, "2026-12-09"), False)

    def test_the_snapshot_folder_ignores_itself(self):
        with tempfile.TemporaryDirectory() as t:
            root = make_root(Path(t))
            git(root, "init", "-q")
            self.assertIs(m.save_snapshot(root, root, "2026-12-09"), True)
            snap = root / m.SNAP_DIR / f"{m.root_key(root)}.json"
            check = subprocess.run(["git", "-C", str(root), "check-ignore", "-q", str(snap)])
            self.assertEqual(check.returncode, 0)


class CountDeliveriesTests(unittest.TestCase):
    def test_count_deliveries(self):
        self.assertEqual(m.count_deliveries(None), 0)
        self.assertEqual(m.count_deliveries(""), 0)
        self.assertEqual(m.count_deliveries("not json"), 0)
        recs = [{"engine": m.ENGINE}, {"engine": "other"}, {"engine": m.ENGINE}]
        self.assertEqual(m.count_deliveries(json.dumps(recs)), 2)
        self.assertEqual(m.count_deliveries(json.dumps({"engine": m.ENGINE})), 0)  # not a list


# ---- Task 2: the whole script over a temporary repository -------------------------------------

SHA = "abc1234"
EMPTY = "0 rows, 0 pairs, 0 deliveries"


def git(cwd, *args):
    subprocess.run(["git", "-C", str(cwd), *args], check=True, capture_output=True)


def make_repo(base: Path) -> Path:
    """A git repository with a linked worktree `.worktrees/wt` whose entry anchors src/w.py."""
    repo = make_root(base.resolve() / "repo")
    git(repo, "init", "-q")
    git(repo, "config", "user.email", "t@example.invalid")
    git(repo, "config", "user.name", "t")
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", "init")
    wt = repo / ".worktrees/wt"
    git(repo, "worktree", "add", "-q", "-b", "wt", str(wt))
    (wt / "docs/boxes/b/c/e.md").write_text("---\nstatus: open\nanchors:\n- src/w.py\n---\nbody\n")
    return repo


def write_db(repo: Path, rows):
    """rows: (project_root or None, kind, path) with kind `deliver` or `edit`; one pair `s1`."""
    folder = repo / ".codescout"
    folder.mkdir(exist_ok=True)
    db = sqlite3.connect(folder / "usage.db")
    db.execute(
        "create table tool_calls (id integer primary key, cc_session_id text, agent_id text, "
        "tool_name text, outcome text, input_json text, project_root text, deliveries_json text, "
        "called_at text, codescout_sha text, codescout_dirty integer)")
    for i, (proot, kind, path) in enumerate(rows, 1):
        if kind == "deliver":
            dj = json.dumps([{"engine": m.ENGINE, "ledger_keys": ["anchored:b/c/e"],
                              "blocks": [{"sha256": "x", "bytes": 100}]}])
            tool, inp = "read_file", json.dumps({"path": path})
        elif kind == "read":  # a read_file with no delivery, such as a read of an entry file
            dj, tool, inp = None, "read_file", json.dumps({"path": path})
        else:
            dj, tool, inp = None, "edit_file", json.dumps({"path": path})
        db.execute("insert into tool_calls values (?,?,?,?,?,?,?,?,?,?,?)",
                   (i, "s1", None, tool, "success", inp, proot and str(proot), dj,
                    f"2026-12-01 10:00:{i:02d}", SHA, 0))
    db.commit()
    db.close()


def run_measure(repo: Path) -> str:
    out = subprocess.run(["python3", "-I", str(SCRIPT), str(repo), "--since", "2026-01-01",
                          "--sha", SHA], capture_output=True, text=True, check=True)
    return out.stdout


def roots_expect(live=EMPTY, snapshot=EMPTY, unjudged=EMPTY, other=EMPTY) -> str:
    return (f"roots (counted binaries): live {live}; snapshot {snapshot}; "
            f"unjudged {unjudged}; other {other}")


class WholeScriptTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.repo = make_repo(Path(self._tmp.name))
        self.wt = self.repo / ".worktrees/wt"

    def test_a_gone_worktree_is_judged_from_its_snapshot(self):
        write_db(self.repo, [(self.wt, "deliver", "src/w.py"), (self.wt, "edit", "src/w.py")])
        run_measure(self.repo)  # the worktree lives: the run saves its snapshot
        git(self.repo, "worktree", "remove", "--force", str(self.wt))
        out = run_measure(self.repo)
        self.assertIn(roots_expect(snapshot="2 rows, 1 pairs, 1 deliveries"), out)
        self.assertIn("(a) (pair, entry) at an edit: 1; delivered on an earlier call: 1", out)
        self.assertIn("snapshot used: " + str(self.wt), out)

    def test_a_gone_worktree_without_a_snapshot_is_unjudged_and_counted(self):
        never = self.repo / ".worktrees/never"
        write_db(self.repo, [(never, "deliver", "src/w.py"), (never, "edit", "src/w.py")])
        out = run_measure(self.repo)
        self.assertIn(roots_expect(unjudged="2 rows, 1 pairs, 1 deliveries"), out)
        self.assertIn("gone worktree without a snapshot 2", out)
        self.assertNotIn("(a) (pair, entry)", out)  # nothing counted: the early-return path

    def test_a_gone_root_outside_the_repository_stays_other(self):
        sibling = self.repo.parent / "repo-sibling/x"
        write_db(self.repo, [(sibling, "deliver", "src/w.py"), (sibling, "edit", "src/w.py")])
        out = run_measure(self.repo)
        self.assertIn(roots_expect(other="2 rows, 1 pairs, 1 deliveries"), out)
        self.assertIn("another or gone project root 2", out)

    def test_a_row_without_project_root_counts_as_the_checkout(self):
        write_db(self.repo, [(None, "deliver", "src/a.py"), (None, "edit", "src/a.py")])
        out = run_measure(self.repo)
        self.assertIn(roots_expect(live="2 rows, 1 pairs, 1 deliveries"), out)

    def test_the_run_names_what_it_saved(self):
        write_db(self.repo, [(self.repo, "deliver", "src/a.py"), (self.repo, "edit", "src/a.py")])
        out = run_measure(self.repo)
        self.assertIn("snapshots: 2 roots saved", out)
        self.assertEqual(len(list((self.repo / m.SNAP_DIR).glob("*.json"))), 2)

    def test_a_run_prints_when_nothing_can_be_saved(self):
        write_db(self.repo, [(self.repo, "deliver", "src/a.py"), (self.repo, "edit", "src/a.py")])
        (self.repo / m.SNAP_DIR).write_text("a file where the folder should be")
        out = run_measure(self.repo)
        self.assertIn("snapshots: not saved (", out)
        self.assertIn("(a) (pair, entry) at an edit: 1", out)

    def test_a_badly_encoded_entry_file_in_a_worktree_does_not_stop_the_reading(self):
        (self.wt / "docs/boxes/b/c/bad.md").write_bytes(b"---\nstatus: open\n\xff\xfe\n---\n")
        write_db(self.repo, [(self.repo, "deliver", "src/a.py"), (self.repo, "edit", "src/a.py")])
        out = run_measure(self.repo)
        self.assertIn("(a) (pair, entry) at an edit: 1", out)
        self.assertIn("snapshots: not saved (", out)

    def test_a_live_root_with_a_saved_snapshot_stays_live(self):
        write_db(self.repo, [(self.repo, "deliver", "src/a.py"), (self.repo, "edit", "src/a.py")])
        run_measure(self.repo)  # saves a snapshot of the checkout
        out = run_measure(self.repo)
        self.assertIn(roots_expect(live="2 rows, 1 pairs, 1 deliveries"), out)
        self.assertNotIn("snapshot used:", out)

    def test_an_entry_created_after_the_read_is_left_out_of_a_prime_for_a_gone_root(self):
        (self.wt / "docs/boxes/b/c/e.md").write_text(
            "---\nstatus: open\ncreated: 2026-12-05\nanchors:\n- src/w.py\n---\nbody\n")
        write_db(self.repo, [(self.wt, "deliver", "src/w.py"), (self.wt, "edit", "src/w.py")])
        run_measure(self.repo)
        git(self.repo, "worktree", "remove", "--force", str(self.wt))
        out = run_measure(self.repo)
        self.assertIn("(a) (pair, entry) at an edit: 1", out)
        self.assertIn("(a') the same without 1 combinations", out)


# ---- The report lines fixed on 2026-12-20 (quality/bugs 2026-12-20-s2-live-measure-py-...) ------


class ReportLineTests(unittest.TestCase):
    def test_bytes_line_takes_the_p99_over_the_pairs_that_got_one(self):
        # 900 pairs got nothing, 99 got 10 B, one got 1000 B. Over all 1000 pairs the p99 is 10;
        # over the 100 pairs that got one it is 1000. The rule's denominator (ruled 2026-12-20) is
        # the second set, so the p99 must come from it too.
        line = m.bytes_line([0] * 900 + [10] * 99 + [1000])
        self.assertIn("average 20 over the 100 pairs that got one (the rule: <= 2048", line)
        self.assertIn("p99 1000", line)
        self.assertIn("average over all 1000 pairs 2", line)

    def test_bytes_line_with_no_byte_does_not_divide_by_zero(self):
        self.assertIn("average 0 over the 0 pairs that got one", m.bytes_line([0, 0]))

    def test_window_note_uses_the_minimum_days_of_the_rule(self):
        self.assertEqual(m.MIN_DAYS, 14)
        self.assertIn("UNDER 14 days: no ruling", m.window_note(13.9))
        self.assertEqual(m.window_note(14.0), "")

    def test_a_read_of_the_entry_file_counts_only_for_that_entry(self):
        f = m._reads_entry_file
        self.assertTrue(f("read_file", {"path": "docs/boxes/b/c/e.md"}, "b/c", "e"))
        self.assertTrue(f("read_file", {"path": "/abs/wt/docs/boxes/b/c/e.md"}, "b/c", "e"))
        self.assertFalse(f("read_file", {"path": "docs/boxes/b/c/ee.md"}, "b/c", "e"))
        self.assertFalse(f("read_file", {"path": "docs/boxes/b/x/e.md"}, "b/c", "e"))
        self.assertFalse(f("edit_file", {"path": "docs/boxes/b/c/e.md"}, "b/c", "e"))
        self.assertFalse(f("read_file", {}, "b/c", "e"))


class ReportWholeScriptTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.repo = make_repo(Path(self._tmp.name))

    def test_a_read_file_of_the_entry_counts_in_the_check_line_and_not_in_the_rule(self):
        # The delivery comes after the edit, so the combination is in the not-delivered group.
        write_db(self.repo, [(self.repo, "read", "docs/boxes/b/c/e.md"),
                             (self.repo, "edit", "src/a.py"),
                             (self.repo, "deliver", "src/a.py")])
        out = run_measure(self.repo)
        self.assertIn("not delivered 1, read 0 (0.0%)", out)  # (e), the pre-registered rule
        self.assertIn("(e') check, NOT the rule", out)
        self.assertIn("not delivered 1, read 1 (100.0%)", out)

    def test_the_a_line_carries_no_threshold(self):
        write_db(self.repo, [(self.repo, "deliver", "src/a.py"), (self.repo, "edit", "src/a.py")])
        out = run_measure(self.repo)
        self.assertNotIn("rule >= 80%", out)
        self.assertIn("(b) bytes per pair that got a delivery: average 100 over the 1 pairs", out)


if __name__ == "__main__":
    unittest.main()
