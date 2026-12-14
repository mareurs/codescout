"""The table loader and the fragment body of the prompt-text-to-box skill refuse what they cannot read."""
import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location(
    "add_entries", ROOT / ".claude/skills/prompt-text-to-box/add_entries.py")
add = importlib.util.module_from_spec(spec)
sys.modules["add_entries"] = add
spec.loader.exec_module(add)


def table(**changes):
    t = {"surface": "surf", "source": "src/prompts/x.md",
         "features": [{"title": "the prompt says A", "body": "A."}],
         "fragments": [{"name": "seg-a", "summary": "s", "holds": "h", "feature": 0}]}
    t.update(changes)
    return t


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


class FragmentBody(unittest.TestCase):
    def test_the_body_names_the_surface_and_the_key_found_by_title(self):
        with tempfile.TemporaryDirectory() as d:
            box = Path(d)
            (box / "2026-12-14-the-prompt-says-a.md").write_text(
                "---\ntitle: the prompt says A\n---\n\nA.\n", encoding="utf-8")
            t = table()
            body = add.fragment_body(t["fragments"][0], t, box)
        self.assertEqual(body, "**Holds:** h\n\n**Part of:** [[surf]]\n\n"
                               "**Provides:** [[2026-12-14-the-prompt-says-a]]\n")

    def test_a_feature_not_yet_filed_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            t = table()
            with self.assertRaisesRegex(add.TableError, "file the features first"):
                add.fragment_body(t["fragments"][0], t, Path(d))


if __name__ == "__main__":
    unittest.main()
