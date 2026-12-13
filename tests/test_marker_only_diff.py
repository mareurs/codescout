"""scripts/marker-only-diff.py against isolated Git fixtures: the check that a content commit adds
`@seg` marker lines and changes no other byte of a prompt file."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "marker-only-diff.py"
BASE = "# Guide\n\nFirst paragraph.\n\n## Second\n\nSecond paragraph.\n"


class MarkerOnlyDiffTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / "repo"
        self.root.mkdir()
        self.env = os.environ.copy()
        for key in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"):
            self.env.pop(key, None)
        self.env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
        self.git("init", "-q")
        self.git("config", "user.email", "fixture@example.invalid")
        self.git("config", "user.name", "Fixture")
        self.write("guide.md", BASE)
        self.git("add", "-A")
        self.git("commit", "-qm", "base")

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def git(self, *args):
        return subprocess.run(
            ["git", "-c", "core.hooksPath=" + os.devnull, "-c", "commit.gpgsign=false", *args],
            cwd=self.root, env=self.env, capture_output=True, text=True,
            check=True, timeout=15).stdout.strip()

    def check(self, *paths):
        return subprocess.run(
            [sys.executable, str(SCRIPT), *paths],
            cwd=self.root, env=self.env, capture_output=True, text=True, timeout=15)

    def test_added_markers_only_passes(self):
        self.write("guide.md", "<!-- @seg intro -->\n# Guide\n\nFirst paragraph.\n\n"
                               "<!-- @seg second -->\n## Second\n\nSecond paragraph.\n")
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_an_unchanged_file_passes(self):
        self.assertEqual(self.check("guide.md").returncode, 0)

    def test_a_changed_word_fails(self):
        self.write("guide.md", "<!-- @seg intro -->\n# Guide\n\nFirst sentence.\n\n"
                               "## Second\n\nSecond paragraph.\n")
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("First sentence.", result.stdout)
        self.assertIn("First paragraph.", result.stdout)

    def test_a_removed_line_fails(self):
        self.write("guide.md", "# Guide\n\nFirst paragraph.\n\n## Second\n")
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("Second paragraph.", result.stdout)

    def test_a_removed_line_starting_with_dashes_is_not_taken_for_a_header(self):
        self.write("guide.md", BASE.replace("First paragraph.", "-- First paragraph."))
        self.git("add", "-A")
        self.git("commit", "-qm", "dashes")
        self.write("guide.md", BASE.replace("First paragraph.\n", ""))
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)

    def test_a_non_seg_comment_fails(self):
        self.write("guide.md", "<!-- @surface x -->\n" + BASE)
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("<!-- @surface x -->", result.stdout)

    def test_a_seg_line_with_prose_around_it_fails(self):
        self.write("guide.md", "see <!-- @seg intro --> here\n" + BASE)
        self.assertEqual(self.check("guide.md").returncode, 1)

    def test_a_marker_with_crlf_and_spaces_passes(self):
        with open(self.root / "guide.md", "w", newline="") as f:
            f.write("  <!-- @seg intro -->  \r\n" + BASE)
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_an_untracked_path_exits_two(self):
        self.write("new.md", "<!-- @seg a -->\ntext\n")
        result = self.check("new.md")
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("new.md", result.stderr)

    def test_an_unknown_path_exits_two(self):
        self.assertEqual(self.check("missing.md").returncode, 2)

    def test_without_a_path_exits_two(self):
        self.assertEqual(self.check().returncode, 2)

    def test_several_paths_report_the_one_that_fails(self):
        self.write("other.md", "other\n")
        self.git("add", "-A")
        self.git("commit", "-qm", "other")
        self.write("guide.md", "<!-- @seg intro -->\n" + BASE)
        self.write("other.md", "changed\n")
        result = self.check("guide.md", "other.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("other.md", result.stdout)

    # A changed word must exit 1 whatever the user's git configuration says.
    def changed_word(self):
        self.write("guide.md", BASE.replace("First paragraph.", "First sentence."))

    def test_forced_colour_ui_does_not_hide_a_changed_word(self):
        self.git("config", "color.ui", "always")
        self.changed_word()
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)

    def test_forced_colour_diff_does_not_hide_a_changed_word(self):
        self.git("config", "color.diff", "always")
        self.changed_word()
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)

    def test_a_textconv_driver_does_not_hide_a_changed_word(self):
        self.write(".gitattributes", "*.md diff=blank\n")
        self.git("add", "-A")
        self.git("commit", "-qm", "attributes")
        self.git("config", "diff.blank.textconv", "tr a-z x")
        self.changed_word()
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)

    def test_no_prefix_config_does_not_hide_a_changed_word(self):
        self.git("config", "diff.noprefix", "true")
        self.changed_word()
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("guide.md", result.stdout)

    def test_a_seg_marker_without_a_name_fails(self):
        self.write("guide.md", "<!-- @seg -->\n" + BASE)
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)

    def test_a_seg_marker_with_a_bad_name_is_still_a_marker(self):
        # Rust `classify` calls `<!-- @seg a b -->` a marker (its name fails the name rule,
        # which `segments()` reports); the diff check mirrors that.
        self.write("guide.md", "<!-- @seg a b -->\n" + BASE)
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_a_line_separator_inside_a_line_does_not_split_it(self):
        for sep in (" ", "\x0b", "\x0c", "\x1c", "\x85"):
            with self.subTest(sep=repr(sep)):
                self.write("guide.md", f"<!-- @seg a -->{sep}injected\n" + BASE)
                result = self.check("guide.md")
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)

    def test_a_control_character_beside_a_marker_is_not_trimmed(self):
        # Rust `trim` strips Unicode White_Space only; \x1c is not one.
        self.write("guide.md", "\x1c<!-- @seg a -->\n" + BASE)
        self.assertEqual(self.check("guide.md").returncode, 1)

    def test_a_binary_change_fails(self):
        with open(self.root / "guide.md", "ab") as f:
            f.write(b"\x00")
        result = self.check("guide.md")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("guide.md", result.stdout)


if __name__ == "__main__":
    unittest.main()
