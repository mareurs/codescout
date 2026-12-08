"""`probe_tool_surface.usage()` counts MCP calls only; the door's rows are counted apart.

The probe's footer prints "N calls ... MCP calls only". A `call:<tool>` row (the
`codescout call` door) is not an MCP call, so N must not include it (bug
2026-11-19-recorder-scope-says-mcp-calls-only-beside-totals-that-include-door-rows).
"""
import importlib.util
import os
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "scripts" / "probe_tool_surface.py"


def load_probe():
    spec = importlib.util.spec_from_file_location("probe_tool_surface", SCRIPT)
    mod = importlib.util.module_from_spec(spec)
    sys.modules.setdefault("probe_tool_surface", mod)
    spec.loader.exec_module(mod)
    return mod


def make_db(path, rows):
    con = sqlite3.connect(path)
    con.execute(
        "CREATE TABLE tool_calls (tool_name TEXT, called_at TEXT, input_json TEXT)"
    )
    for tool in rows:
        con.execute(
            "INSERT INTO tool_calls VALUES (?, datetime('now'), NULL)", (tool,)
        )
    con.commit()
    con.close()


class UsageCountsMcpCallsOnly(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = os.path.join(self.tmp.name, "usage.db")
        self.probe = load_probe()

    def test_the_total_leaves_door_rows_out(self):
        make_db(self.db, ["symbols", "symbols", "call:doc", "call:doc", "call:doc"])
        calls, _seen, _actions, _first, _last, total = self.probe.usage(self.db)
        self.assertEqual(total, 2, "door rows are not MCP calls")
        self.assertEqual(calls["symbols"], 2)

    def test_a_door_row_stays_visible_in_the_per_tool_counts(self):
        make_db(self.db, ["symbols", "call:doc"])
        calls = self.probe.usage(self.db)[0]
        self.assertEqual(calls["call:doc"], 1, "the JSON output still carries it")

    def test_door_calls_is_the_sum_of_the_door_rows(self):
        make_db(self.db, ["symbols", "call:doc", "call:librarian", "call:doc"])
        calls = self.probe.usage(self.db)[0]
        self.assertEqual(self.probe.door_calls(calls), 3)

    def test_a_database_of_door_rows_only_has_zero_mcp_calls(self):
        make_db(self.db, ["call:doc"])
        total = self.probe.usage(self.db)[5]
        self.assertEqual(total, 0)

    def test_the_total_leaves_native_rows_out(self):
        make_db(self.db, ["symbols", "native:Read", "native:Edit", "call:doc"])
        calls, _seen, _actions, _first, _last, total = self.probe.usage(self.db)
        self.assertEqual(total, 1, "native rows are not MCP calls")
        self.assertEqual(calls["native:Read"], 1, "the JSON output still carries it")
        self.assertEqual(self.probe.native_calls(calls), 2)
        self.assertEqual(self.probe.door_calls(calls), 1, "counted apart from the door's")


class BinaryIsNotStale(unittest.TestCase):
    """Default `--binary` is the newer of the debug and release builds, and an old one is flagged
    (bug 2026-11-24-probe-tool-surface-py-measures-target-debug-codescout-by)."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = self.tmp.name
        self.probe = load_probe()

    def build(self, kind, mtime):
        path = os.path.join(self.root, "target", kind, "codescout")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        Path(path).write_text("")
        os.utime(path, (mtime, mtime))
        return path

    def test_the_newer_of_debug_and_release_is_chosen(self):
        self.build("debug", 1_000)
        release = self.build("release", 2_000)
        self.assertEqual(self.probe.resolve_binary(self.root), release)

    def test_debug_wins_when_it_is_the_newer(self):
        debug = self.build("debug", 3_000)
        self.build("release", 2_000)
        self.assertEqual(self.probe.resolve_binary(self.root), debug)

    def test_a_single_build_is_chosen(self):
        release = self.build("release", 2_000)
        self.assertEqual(self.probe.resolve_binary(self.root), release)

    def test_an_explicit_binary_is_kept(self):
        self.build("release", 2_000)
        self.assertEqual(self.probe.resolve_binary(self.root, "/x/y"), "/x/y")

    def test_no_build_falls_back_to_the_debug_path(self):
        self.assertEqual(
            self.probe.resolve_binary(self.root),
            os.path.join(self.root, "target/debug/codescout"),
        )

    def test_a_binary_older_than_the_src_commit_is_flagged(self):
        binary = self.build("debug", 1_000)
        note = self.probe.stale_note(binary, 2_000)
        self.assertIn("older", note)
        self.assertIn(binary, note)

    def test_a_binary_newer_than_the_src_commit_is_not_flagged(self):
        binary = self.build("debug", 3_000)
        self.assertIsNone(self.probe.stale_note(binary, 2_000))

    def test_an_unknown_src_commit_time_is_not_flagged(self):
        binary = self.build("debug", 1_000)
        self.assertIsNone(self.probe.stale_note(binary, None))


if __name__ == "__main__":
    unittest.main()
