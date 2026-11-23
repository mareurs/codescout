"""Acceptance for the door view of friction-probe: `call:<tool>` rows of usage.db.

Unit tests load the script by path (it has a `__main__` guard); end-to-end tests run it as a
subprocess with `--json` on a fixture database. No test reads the real usage.db.
"""
import importlib.util
import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

PROBE = Path(os.environ.get("FRICTION_PROBE", Path(__file__).resolve().parents[1] / "scripts/friction-probe.py"))
CONV = "conversation-1"


def load_probe():
    spec = importlib.util.spec_from_file_location("friction_probe_under_test", PROBE)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def box_input(key, verb, *args):
    return json.dumps({"key": key, "verb": verb, "args": list(args)})


class DoorDb:
    """A `tool_calls` table with the columns the door view reads, and a helper to add rows."""

    def __init__(self, directory):
        self.path = Path(directory) / "usage.db"
        self.next_id = 1
        conn = sqlite3.connect(self.path)
        conn.execute("""CREATE TABLE tool_calls (
            id INTEGER PRIMARY KEY, tool_name TEXT, called_at TEXT, started_at TEXT, outcome TEXT,
            err_family TEXT, error_msg TEXT, input_json TEXT, session_id TEXT, cc_session_id TEXT,
            codescout_sha TEXT, codescout_dirty INTEGER)""")
        conn.commit()
        conn.close()

    def add(self, tool="call:box", outcome="success", msg=None, input_json=None, *,
            called="2026-11-23 10:00:01.000", started=None, cc=CONV, session=None, family=None,
            sha="build", dirty=0):
        row_id = self.next_id
        self.next_id += 1
        with sqlite3.connect(self.path) as conn:
            conn.execute(
                "INSERT INTO tool_calls VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
                (row_id, tool, called, started, outcome, family, msg, input_json,
                 session or f"door-{row_id}", cc, sha, dirty))
        return row_id


class DoorUnitTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.probe = load_probe()

    def test_unit_of_a_box_row_names_key_and_verb(self):
        self.assertEqual(self.probe.door_unit("call:box", box_input("bugs", "edit")), "call:box/bugs/edit")
        self.assertEqual(
            self.probe.door_unit("call:box", '{"key":null,"verb":"repoint","args":[]}'),
            "call:box/-/repoint")

    def test_unit_of_py_and_doc_rows(self):
        self.assertEqual(self.probe.door_unit("call:py", '{"script":"-","args":[]}'), "call:py/-")
        self.assertEqual(
            self.probe.door_unit("call:py", '{"script":".codescout/scripts/repoint.py","args":[]}'),
            "call:py/.codescout/scripts/repoint.py")
        self.assertEqual(self.probe.door_unit("call:doc", '{"action":"find"}'), "call:doc/find")
        self.assertEqual(self.probe.door_unit("call:doc", '{"filter":{}}'), "call:doc")

    def test_unit_falls_back_to_the_tool_name_when_input_is_null_or_malformed(self):
        for raw in (None, "", "not json", "[1,2]", '{"key":"bugs"}'):
            self.assertEqual(self.probe.door_unit("call:box", raw), "call:box", raw)

    def test_class_comes_from_the_exit_code_not_from_not_done_text(self):
        cls = self.probe.door_class
        self.assertEqual(cls("error", "exit code 2: a live entry already has this title"), "refusal")
        self.assertEqual(cls("error", "exit code 2: NOT DONE — the file has no title"), "refusal")
        self.assertEqual(cls("error", "exit code 1: not committed: git commit refused"), "failure")
        self.assertEqual(cls("error", "unknown action 'help' — expected one of: find"), "failure")
        self.assertEqual(cls("error", None), "failure")
        self.assertEqual(cls("recoverable_error", "exit code 2: x"), "refusal")
        self.assertEqual(cls("success", None), "ok")
        self.assertEqual(cls("pending_ack", None), "other")

    def test_message_loses_the_exit_prefix_and_the_project_path(self):
        self.assertEqual(
            self.probe.door_message("exit code 2: in entry `/p/docs/x.md` of box", "/p"),
            "in entry `<project>/docs/x.md` of box")
        self.assertEqual(self.probe.door_message(None, "/p"), "")
        self.assertEqual(self.probe.door_message("no prefix", None), "no prefix")


def interval(row_id, started, called, cc=CONV):
    return {"id": row_id, "skey": cc, "started_at": started, "called_at": called}


class NestedTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.probe = load_probe()

    def marks(self, *rows):
        count = self.probe.mark_nested(list(rows))
        return [r["nested"] for r in rows], count

    def test_a_contained_interval_of_the_same_conversation_is_nested(self):
        parent = interval(2, "2026-11-23 08:51:44.052", "2026-11-23 08:51:46.671")
        child = interval(1, "2026-11-23 08:51:46.518", "2026-11-23 08:51:46.647")
        self.assertEqual(self.marks(parent, child), ([False, True], 1))

    def test_overlapping_but_not_contained_is_not_nested(self):
        a = interval(1, "2026-11-23 10:00:00.000", "2026-11-23 10:00:02.000")
        b = interval(2, "2026-11-23 10:00:01.000", "2026-11-23 10:00:03.000")
        self.assertEqual(self.marks(a, b), ([False, False], 0))

    def test_another_conversation_or_a_missing_started_at_is_not_nested(self):
        parent = interval(2, "2026-11-23 10:00:00.000", "2026-11-23 10:00:05.000")
        other = interval(1, "2026-11-23 10:00:01.000", "2026-11-23 10:00:02.000", cc="other")
        self.assertEqual(self.marks(parent, other), ([False, False], 0))
        unknown = interval(3, None, "2026-11-23 10:00:02.000")
        self.assertEqual(self.marks(parent, unknown), ([False, False], 0))
        blind_parent = interval(4, None, "2026-11-23 10:00:09.000")
        child = interval(5, "2026-11-23 10:00:06.000", "2026-11-23 10:00:07.000")
        self.assertEqual(self.marks(blind_parent, child), ([False, False], 0))

    def test_identical_intervals_are_not_nested(self):
        a = interval(1, "2026-11-23 10:00:00.000", "2026-11-23 10:00:01.000")
        b = interval(2, "2026-11-23 10:00:00.000", "2026-11-23 10:00:01.000")
        self.assertEqual(self.marks(a, b), ([False, False], 0))

    def test_a_child_that_ends_when_its_parent_ends_is_nested(self):
        parent = interval(2, "2026-11-23 10:00:00.000", "2026-11-23 10:00:05.000")
        child = interval(1, "2026-11-23 10:00:01.000", "2026-11-23 10:00:05.000")
        self.assertEqual(self.marks(parent, child), ([False, True], 1))

    def test_a_child_that_starts_with_a_longer_parent_is_nested_in_either_row_order(self):
        parent = interval(2, "2026-11-23 10:00:00.000", "2026-11-23 10:00:05.000")
        child = interval(1, "2026-11-23 10:00:00.000", "2026-11-23 10:00:02.000")
        self.assertEqual(self.marks(parent, child), ([False, True], 1))
        parent = interval(2, "2026-11-23 10:00:00.000", "2026-11-23 10:00:05.000")
        child = interval(1, "2026-11-23 10:00:00.000", "2026-11-23 10:00:02.000")
        self.assertEqual(self.marks(child, parent), ([True, False], 1))


    def test_a_chain_marks_every_inner_level(self):
        outer = interval(3, "2026-11-23 10:00:00.000", "2026-11-23 10:00:09.000")
        middle = interval(2, "2026-11-23 10:00:01.000", "2026-11-23 10:00:08.000")
        inner = interval(1, "2026-11-23 10:00:02.000", "2026-11-23 10:00:03.000")
        self.assertEqual(self.marks(outer, middle, inner), ([False, True, True], 2))


class LoadRowsTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.probe = load_probe()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = DoorDb(self.tmp.name)

    def test_load_rows_door_returns_units_classes_and_the_conversation_as_the_key(self):
        self.db.add("call:box", "success", input_json=box_input("bugs", "close"))
        self.db.add("call:box", "error", "exit code 2: refused", box_input("bugs", "close"),
                    called="2026-11-23 10:00:02.000", session="door-77")
        self.db.add("grep", "success")
        rows = self.probe.load_rows(self.db.path, None, "sid", rows="door")
        self.assertEqual([r["tool_name"] for r in rows], ["call:box/bugs/close"] * 2)
        self.assertEqual([r["cls"] for r in rows], ["ok", "refusal"])
        self.assertEqual({r["skey"] for r in rows}, {CONV})
        self.assertEqual([r["unit"] for r in rows], ["call:box/bugs/close"] * 2)
        self.assertEqual(rows[1]["error_msg"], "refused")

    def test_door_rows_leave_nested_rows_out_unless_asked(self):
        self.db.add("call:box", "success", input_json=box_input("bugs", "edit"),
                    started="2026-11-23 10:00:01.000", called="2026-11-23 10:00:02.000")
        self.db.add("call:box", "success", input_json=box_input("bugs", "provenance"),
                    started="2026-11-23 10:00:00.000", called="2026-11-23 10:00:03.000")
        default = self.probe.load_rows(self.db.path, None, "sid", rows="door")
        self.assertEqual([r["tool_name"] for r in default], ["call:box/bugs/provenance"])
        every = self.probe.load_rows(self.db.path, None, "sid", rows="door", include_nested=True)
        self.assertEqual(sorted(r["tool_name"] for r in every),
                         ["call:box/bugs/edit", "call:box/bugs/provenance"])
        self.assertEqual([r["nested"] for r in every if r["unit"].endswith("edit")], [True])

    def test_unit_prefix_limits_the_rows(self):
        self.db.add("call:box", "success", input_json=box_input("bugs", "close"))
        self.db.add("call:box", "success", input_json=box_input("adr", "edit"))
        rows = self.probe.load_rows(self.db.path, None, "sid", rows="door", unit="call:box/bugs/")
        self.assertEqual([r["tool_name"] for r in rows], ["call:box/bugs/close"])

    def test_load_rows_mcp_is_unchanged_and_leaves_door_rows_out(self):
        self.db.add("grep", "success")
        self.db.add("call:box", "success", input_json=box_input("bugs", "close"))
        rows = self.probe.load_rows(self.db.path, None, "sid")
        self.assertEqual(len(rows), 1)
        self.assertEqual(set(rows[0]),
                         {"id", "tool_name", "called_at", "outcome", "err_family", "error_msg", "skey"})


if __name__ == "__main__":
    unittest.main()
