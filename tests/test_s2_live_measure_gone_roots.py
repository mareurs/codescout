"""The S2 live measure keeps the rows of gone worktrees: the snapshot store and the root class.

Design: docs/superpowers/specs/2026-12-09-s2-measure-keeps-the-rows-of-gone-worktrees-design.md.
The script reads usage.db rows by `project_root`; a worktree that is gone used to drop its rows
without a count. Each test names the change that would make it fail: `root_class` testing the
prefix without the `/`, `load_snapshot` letting a corrupt file raise, `root_key` using only the
directory name, `save_snapshot` letting an `OSError` out.
"""

import importlib.util
import json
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


class CountDeliveriesTests(unittest.TestCase):
    def test_count_deliveries(self):
        self.assertEqual(m.count_deliveries(None), 0)
        self.assertEqual(m.count_deliveries(""), 0)
        self.assertEqual(m.count_deliveries("not json"), 0)
        recs = [{"engine": m.ENGINE}, {"engine": "other"}, {"engine": m.ENGINE}]
        self.assertEqual(m.count_deliveries(json.dumps(recs)), 2)
        self.assertEqual(m.count_deliveries(json.dumps({"engine": m.ENGINE})), 0)  # not a list


if __name__ == "__main__":
    unittest.main()
