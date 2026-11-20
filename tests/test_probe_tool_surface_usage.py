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


if __name__ == "__main__":
    unittest.main()
