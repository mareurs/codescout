"""`scripts/measure-deep-agent-baseline.py` leaves `codescout call` rows (`call:<tool>`) out.

The window is the caller's (`--start`/`--end`), so a window after the door shipped holds door rows.
They are not MCP calls: each has a process session of its own (`door-<pid>`), none carries a
client, and one that fails between two MCP errors of a conversation would break their adjacency.
Counted in, they move every rate, the latency percentiles, the session counts and the sequence
proxy. The test builds one database with and one without door rows and requires the same report.
"""

import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(os.environ.get(
    "DEEP_AGENT_BASELINE",
    Path(__file__).resolve().parents[1] / "scripts/measure-deep-agent-baseline.py"))

FAMILY = "il3_pipe_to_trimmer"

# (tool, called_at, latency_ms, outcome, overflowed, session_id, cc_session_id, err_family)
MCP_ROWS = [
    ("grep", "2026-10-01 00:00:01", 10, "success", 0, "s1", "conv", None),
    ("grep", "2026-10-01 00:00:02", 20, "recoverable_error", 0, "s1", "conv", FAMILY),
    # the door row sits here, between the two errors
    ("grep", "2026-10-01 00:00:04", 30, "recoverable_error", 0, "s1", "conv", FAMILY),
    ("symbols", "2026-10-01 00:00:05", 40, "success", 1, "s1", "conv", None),
]
DOOR_ROWS = [
    ("call:doc", "2026-10-01 00:00:03", 5000, "error", 1, "door-77", "conv", "door_family"),
    ("call:doc", "2026-10-01 00:00:06", 7000, "success", 0, "door-78", "other-conv", None),
]
# `codescout box at` rows (`native:<Tool>`): a success of a process session of its own, one of them
# between the two errors of the conversation.
NATIVE_ROWS = [
    ("native:Read", "2026-10-01 00:00:03", 900, "success", 0, "native-81", "conv", None),
    ("native:Edit", "2026-10-01 00:00:07", 800, "success", 0, "native-82", "conv", None),
]


class DeepAgentBaselineDoorRows(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def make_db(self, name, rows):
        db = Path(self.tmp.name) / name
        with sqlite3.connect(db) as conn:
            conn.execute(
                "CREATE TABLE tool_calls (id INTEGER PRIMARY KEY, tool_name TEXT, called_at TEXT, "
                "latency_ms INTEGER, outcome TEXT, overflowed INTEGER, input_json TEXT, "
                "output_json TEXT, session_id TEXT, cc_session_id TEXT, err_family TEXT, "
                "project_root TEXT, codescout_sha TEXT, codescout_dirty INTEGER)")
            for tool, at, ms, outcome, ovf, sid, cc, family in sorted(rows, key=lambda r: r[1]):
                conn.execute(
                    "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed, "
                    "input_json, session_id, cc_session_id, err_family, project_root, codescout_sha, "
                    "codescout_dirty) VALUES (?,?,?,?,?,'{}',?,?,?,'/p','sha',0)",
                    (tool, at, ms, outcome, ovf, sid, cc, family))
        return db

    def report(self, db):
        out = Path(self.tmp.name) / (db.name + ".json")
        result = subprocess.run(
            [sys.executable, "-I", str(SCRIPT), "--db", str(db), "--start", "2026-10-01",
             "--end", "2026-10-02", "--output", str(out)],
            capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(out.read_text())

    def test_door_rows_change_neither_the_summary_nor_the_sequence_proxy(self):
        plain = self.make_db("plain.db", MCP_ROWS)
        mixed = self.make_db("mixed.db", MCP_ROWS + DOOR_ROWS)
        with sqlite3.connect(mixed) as conn:  # the rows are there, or equality proves nothing
            self.assertEqual(conn.execute(
                "SELECT COUNT(*) FROM tool_calls WHERE tool_name = 'call:doc'").fetchone()[0], 2)
        before, after = self.report(plain), self.report(mixed)
        for key in ("window", "sequence_proxy", "calibration"):
            self.assertEqual(after[key], before[key], key)
        # And the figures themselves are the MCP ones: the two errors stay adjacent.
        self.assertEqual(after["window"]["calls"], 4)
        self.assertEqual(after["window"]["distinct_nonempty_session_id"], 1)
        self.assertEqual(after["window"]["latency_ms"]["p99"], before["window"]["latency_ms"]["p99"])
        self.assertEqual(after["sequence_proxy"]["repeated_family_pairs"], 1)
        self.assertEqual([t["tool"] for t in after["window"]["by_tool"]], ["grep", "symbols"])

    def test_native_rows_change_neither_the_summary_nor_the_sequence_proxy(self):
        plain = self.make_db("plain.db", MCP_ROWS)
        mixed = self.make_db("native.db", MCP_ROWS + NATIVE_ROWS)
        with sqlite3.connect(mixed) as conn:  # the rows are there, or equality proves nothing
            self.assertEqual(conn.execute(
                "SELECT COUNT(*) FROM tool_calls WHERE tool_name LIKE 'native:%'").fetchone()[0], 2)
        before, after = self.report(plain), self.report(mixed)
        for key in ("window", "sequence_proxy", "calibration"):
            self.assertEqual(after[key], before[key], key)
        self.assertEqual(after["window"]["calls"], 4)


if __name__ == "__main__":
    unittest.main()
