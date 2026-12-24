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
from datetime import datetime, timedelta, timezone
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

    def __init__(self, directory, exit_column=True):
        self.path = Path(directory) / "usage.db"
        self.next_id = 1
        self.exit_column = exit_column
        conn = sqlite3.connect(self.path)
        conn.execute(f"""CREATE TABLE tool_calls (
            id INTEGER PRIMARY KEY, tool_name TEXT, called_at TEXT, started_at TEXT, outcome TEXT,
            err_family TEXT, error_msg TEXT, input_json TEXT, session_id TEXT, cc_session_id TEXT,
            codescout_sha TEXT, codescout_dirty INTEGER{", command_exit INTEGER, client_name TEXT, output_json TEXT" if exit_column else ""})""")
        conn.commit()
        conn.close()

    def add(self, tool="call:box", outcome="success", msg=None, input_json=None, *,
            called="2026-11-23 10:00:01.000", started=None, cc=CONV, session=None, family=None,
            sha="build", dirty=0, exit_code=None, client=None):
        row_id = self.next_id
        self.next_id += 1
        with sqlite3.connect(self.path) as conn:
            columns = ("id, tool_name, called_at, started_at, outcome, err_family, error_msg, "
                       "input_json, session_id, cc_session_id, codescout_sha, codescout_dirty")
            values = [row_id, tool, called, started, outcome, family, msg, input_json,
                      session or f"door-{row_id}", cc, sha, dirty]
            if self.exit_column:
                columns += ", command_exit, client_name"
                values += [exit_code, client]
            conn.execute(f"INSERT INTO tool_calls ({columns}) VALUES ({','.join('?' * len(values))})",
                         values)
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
            self.probe.door_unit("call:py", '{"script":".codescout/box/scripts/repoint.py","args":[]}'),
            "call:py/.codescout/box/scripts/repoint.py")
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


class DoorReportTests(unittest.TestCase):
    """End to end: the probe as a subprocess with `--json` on a fixture database."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = DoorDb(self.tmp.name)

    def run_probe(self, *args):
        return subprocess.run(
            [sys.executable, "-I", str(PROBE), "--db", str(self.db.path), "--json", *args],
            capture_output=True, text=True, timeout=30)

    def report(self, *args):
        result = self.run_probe(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def close_rows(self):
        close = box_input("bugs", "close")
        self.db.add("call:box", "success", input_json=close, called="2026-11-23 10:00:01.000")
        self.db.add("call:box", "success", input_json=close, called="2026-11-23 10:00:02.000")
        self.db.add("call:box", "error", "exit code 2: a live entry already has this title",
                    close, called="2026-11-23 10:00:03.000")
        self.db.add("call:box", "error", "exit code 1: not committed: git commit refused",
                    close, called="2026-11-23 10:00:04.000")

    def test_door_report_counts_classes_per_unit(self):
        self.close_rows()
        r = self.report("--rows", "door")
        self.assertEqual((r["rows"], r["calls"], r["errors"]), ("door", 4, 2))
        self.assertEqual(r["class_table"], [
            {"unit": "call:box/bugs/close", "calls": 4, "ok": 2, "refusal": 1, "failure": 1, "other": 0}])

    def test_door_report_leaves_out_nested_rows_and_counts_them(self):
        self.db.add("call:box", "success", input_json=box_input("bugs", "edit"),
                    started="2026-11-23 10:00:01.000", called="2026-11-23 10:00:02.000")
        self.db.add("call:box", "success", input_json=box_input("bugs", "provenance"),
                    started="2026-11-23 10:00:00.000", called="2026-11-23 10:00:03.000")
        r = self.report("--rows", "door")
        self.assertEqual((r["calls"], r["nested_excluded"]), (1, 1))
        self.assertEqual([c["unit"] for c in r["class_table"]], ["call:box/bugs/provenance"])

    def test_include_nested_keeps_them(self):
        self.db.add("call:box", "success", input_json=box_input("bugs", "edit"),
                    started="2026-11-23 10:00:01.000", called="2026-11-23 10:00:02.000")
        self.db.add("call:box", "success", input_json=box_input("bugs", "provenance"),
                    started="2026-11-23 10:00:00.000", called="2026-11-23 10:00:03.000")
        r = self.report("--rows", "door", "--include-nested")
        self.assertEqual((r["calls"], r["nested_excluded"]), (2, 0))

    def test_unit_prefix_limits_every_table(self):
        self.close_rows()
        self.db.add("call:box", "error", "exit code 2: x", box_input("adr", "edit"),
                    called="2026-11-23 10:00:05.000")
        r = self.report("--rows", "door", "--unit", "call:box/adr/")
        self.assertEqual((r["calls"], r["errors"]), (1, 1))
        self.assertEqual([c["unit"] for c in r["class_table"]], ["call:box/adr/edit"])
        self.assertEqual([c["tool"] for c in r["coverage_by_tool"]], ["call:box/adr/edit"])

    def test_a_refusal_repeated_with_the_same_reason_is_an_immediate_repeat(self):
        edit = box_input("adr", "edit")
        for second in ("01", "02"):
            self.db.add("call:box", "error", "exit code 2: `fields` is not a key of `edit`",
                        edit, called=f"2026-11-23 10:00:{second}.000")
        rows = {x["err_family"]: x for x in self.report("--rows", "door")["immediate_repeat"]}
        self.assertEqual(rows["call:box/adr/edit [refusal]"], {
            "err_family": "call:box/adr/edit [refusal]", "errors": 2, "immediate_repeats": 1,
            "repeat_rate": 0.5, "via_msg_proxy": 2})

    def test_calls_to_recovery_runs_on_door_rows(self):
        close = box_input("bugs", "close")
        self.db.add("call:box", "error", "exit code 2: refused", close, called="2026-11-23 10:00:01.000")
        self.db.add("call:box", "success", input_json=close, called="2026-11-23 10:00:02.000")
        rows = {x["err_family"]: x for x in self.report("--rows", "door")["calls_to_recovery"]}
        row = rows["call:box/bugs/close [refusal]"]
        self.assertEqual((row["errors"], row["recovered"]), (1, 1))

    def test_the_door_report_has_no_mcp_only_sections_and_states_the_key_caveat(self):
        self.close_rows()
        r = self.report("--rows", "door")
        self.assertNotIn("run_command_failures_recorded_as_success", r)
        self.assertNotIn("by_client", r)
        self.assertIn("not measured", r["session_key_note"])
        self.assertEqual(r["session_key"], "cc_session_id")

    def test_default_rows_json_is_identical_to_rows_mcp(self):
        self.db.add("grep", "error", "boom", family="il3")
        self.db.add("grep", "success")
        self.close_rows()
        default = self.report()
        self.assertEqual(default, self.report("--rows", "mcp"))
        self.assertNotIn("rows", default)
        self.assertEqual(default["calls"], 2)

    def test_door_text_report_prints_the_class_table_and_no_mcp_only_sections(self):
        self.close_rows()
        self.db.add("grep", "success")
        door = subprocess.run(
            [sys.executable, "-I", str(PROBE), "--db", str(self.db.path), "--rows", "door"],
            capture_output=True, text=True, timeout=30)
        self.assertEqual(door.returncode, 0, door.stderr)
        self.assertIn("door rows: calls per unit by class", door.stdout)
        self.assertIn("call:box/bugs/close", door.stdout)
        self.assertIn("not measured", door.stdout)
        self.assertNotIn("run_command failures recorded as success", door.stdout)
        self.assertNotIn("calls by MCP client", door.stdout)
        mcp = subprocess.run(
            [sys.executable, "-I", str(PROBE), "--db", str(self.db.path)],
            capture_output=True, text=True, timeout=30)
        self.assertIn("run_command failures recorded as success", mcp.stdout + mcp.stderr)


    def test_an_empty_door_corpus_exits_1_with_a_message(self):
        self.db.add("grep", "success")
        result = self.run_probe("--rows", "door")
        self.assertEqual(result.returncode, 1)
        self.assertIn("empty corpus", result.stderr)


def split_fixture(db, door=False):
    """30 + 14 calls of one unit (3 and 1 errors) and 12 + 8 of another (2 and 4), across 2026-11-23."""
    def rows(tool, n, errors, day, build, process):
        for i in range(n):
            failed = i < errors
            if door:
                db.add("call:box", "error" if failed else "success",
                       "exit code 2: boom" if failed else None, box_input(*tool),
                       called=f"2026-11-{day} 10:{i:02d}:00.000", sha=build, session=f"{process}-{tool[1]}-{i}")
            else:
                db.add(tool, "error" if failed else "success", "boom" if failed else None,
                       called=f"2026-11-{day} 10:{i:02d}:00.000", sha=build, session=process)
    rows(("bugs", "close") if door else "grep", 30, 3, "22", "b1", "p1")
    rows(("bugs", "close") if door else "grep", 14, 1, "23", "b2", "p2")
    rows(("adr", "edit") if door else "read_file", 12, 2, "22", "b1", "p1")
    rows(("adr", "edit") if door else "read_file", 8, 4, "23", "b2", "p2")


# What `--split-at '2026-11-23 00:00:00' --json` printed on split_fixture(db) before `split_stats`
# was extracted from `compare_split`.
MCP_SPLIT_BEFORE_EXTRACTION = json.loads(r"""
{
    "cutoff": "2026-11-23 00:00:00",
    "clean_builds_only": false,
    "before": {
        "calls": 42,
        "errors": 5,
        "rate": 11.9
    },
    "after": {
        "calls": 22,
        "errors": 5,
        "rate_crude": 22.73,
        "rate_mix_adjusted": 19.39,
        "mix_coverage": 100.0
    },
    "effect_pp": -7.48,
    "poisson_noise_pp": 10.16,
    "sigma": -0.74,
    "calls_needed_per_arm_80pct": 294,
    "shortfall_x": 13.3,
    "arm_blend": {
        "before": {
            "builds": 1,
            "procs": 1,
            "calls": 42,
            "dirty_excluded": 0,
            "dirty_in_arm": 0
        },
        "after": {
            "builds": 1,
            "procs": 1,
            "calls": 22,
            "dirty_excluded": 0,
            "dirty_in_arm": 0
        }
    },
    "per_tool": [
        {
            "tool": "grep",
            "n_before": 30,
            "rate_before": 10.0,
            "n_after": 14,
            "rate_after": 7.14,
            "underpowered": true
        }
    ]
}
""")


class SplitTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = DoorDb(self.tmp.name)

    def split(self, *args):
        result = subprocess.run(
            [sys.executable, "-I", str(PROBE), "--db", str(self.db.path), "--split-at",
             "2026-11-23 00:00:00", "--json", *args],
            capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_split_at_json_is_unchanged_by_the_extraction(self):
        split_fixture(self.db)
        self.assertEqual(self.split(), MCP_SPLIT_BEFORE_EXTRACTION)

    def test_door_split_reports_rates_before_and_after_per_unit(self):
        split_fixture(self.db, door=True)
        r = self.split("--rows", "door")
        want = MCP_SPLIT_BEFORE_EXTRACTION
        self.assertEqual(r["before"], want["before"])
        self.assertEqual(r["after"], want["after"])
        self.assertEqual((r["effect_pp"], r["sigma"]), (want["effect_pp"], want["sigma"]))
        self.assertEqual(r["per_tool"], [dict(want["per_tool"][0], tool="call:box/bugs/close")])
        # one door call is one process; builds are the CLI's builds
        self.assertEqual(r["arm_blend"]["before"]["builds"], 1)
        self.assertEqual(r["arm_blend"]["before"]["procs"], 42)

    def test_door_split_excludes_nested_rows_from_both_arms(self):
        split_fixture(self.db, door=True)
        self.db.add("call:box", "error", "exit code 1: inner", box_input("bugs", "edit"),
                    started="2026-11-22 12:00:01.000", called="2026-11-22 12:00:02.000")
        self.db.add("call:box", "success", input_json=box_input("bugs", "provenance"),
                    started="2026-11-22 12:00:00.000", called="2026-11-22 12:00:03.000")
        r = self.split("--rows", "door")
        self.assertEqual(r["before"]["calls"], 43)
        self.assertEqual(r["before"]["errors"], 5)
        every = self.split("--rows", "door", "--include-nested")
        self.assertEqual((every["before"]["calls"], every["before"]["errors"]), (44, 6))

    def test_door_split_clean_only_drops_the_dirty_calls_from_the_arm(self):
        split_fixture(self.db, door=True)
        for i in range(5):
            self.db.add("call:box", "success", input_json=box_input("bugs", "close"),
                        called=f"2026-11-23 11:{i:02d}:00.000", sha="b3", dirty=1)
        every = self.split("--rows", "door")
        self.assertEqual(every["after"]["calls"], 27)
        self.assertEqual(every["arm_blend"]["after"]["dirty_in_arm"], 5)
        clean = self.split("--rows", "door", "--clean-only")
        self.assertEqual(clean["after"]["calls"], 22)
        self.assertEqual((clean["arm_blend"]["after"]["dirty_excluded"],
                          clean["arm_blend"]["after"]["dirty_in_arm"]), (5, 0))
        self.assertEqual(clean["arm_blend"]["after"]["builds"], 1)


    def test_a_door_call_exactly_at_the_cutoff_is_in_the_after_arm_as_in_mcp_mode(self):
        split_fixture(self.db, door=True)
        self.db.add("call:box", "success", input_json=box_input("bugs", "close"),
                    called="2026-11-23 00:00:00")
        r = self.split("--rows", "door")
        self.assertEqual((r["before"]["calls"], r["after"]["calls"]), (42, 23))


    def test_door_split_with_one_side_empty_reports_the_error(self):
        # MCP rows on both sides: only the door population has an empty side.
        self.db.add("grep", "success", called="2026-11-22 10:00:00.000")
        self.db.add("grep", "success", called="2026-11-23 10:00:00.000")
        self.db.add("call:box", "success", input_json=box_input("bugs", "close"),
                    called="2026-11-22 10:00:00.000")
        self.assertEqual(self.split("--rows", "door"), {"error": "one side of the split is empty"})

    def test_door_split_unit_prefix_limits_the_units(self):
        split_fixture(self.db, door=True)
        r = self.split("--rows", "door", "--unit", "call:box/adr/")
        self.assertEqual((r["before"]["calls"], r["after"]["calls"]), (12, 8))


class AdoptionTests(unittest.TestCase):
    """Who uses a unit: calls, distinct conversations and classes, with the builder left out."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = DoorDb(self.tmp.name)
        close, edit = box_input("bugs", "close"), box_input("adr", "edit")
        self.db.add("call:box", "success", input_json=close, called="2026-11-23 10:00:01.000", cc="builder")
        self.db.add("call:box", "success", input_json=close, called="2026-11-23 10:00:02.000", cc="builder")
        self.db.add("call:box", "error", "exit code 2: refused", close, called="2026-11-23 10:00:03.000", cc="builder")
        self.db.add("call:box", "error", "exit code 1: crashed", close, called="2026-11-23 10:00:04.000", cc="other")
        self.db.add("call:box", "success", input_json=edit, called="2026-11-23 10:00:05.000", cc="builder")

    def run_probe(self, *args):
        return subprocess.run(
            [sys.executable, "-I", str(PROBE), "--db", str(self.db.path), "--json", *args],
            capture_output=True, text=True, timeout=30)

    def adoption(self, *args):
        result = self.run_probe("--rows", "door", "--adoption", *args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return {row["unit"]: row for row in json.loads(result.stdout)["adoption"]}

    def test_adoption_counts_distinct_conversations_per_unit(self):
        table = self.adoption()
        self.assertEqual(table["call:box/bugs/close"], {
            "unit": "call:box/bugs/close", "calls": 4, "sessions": 2, "ok": 2, "refusal": 1,
            "failure": 1, "other": 0, "no_conversation": 0,
            "first": "2026-11-23 10:00:01.000", "last": "2026-11-23 10:00:04.000"})
        self.assertEqual((table["call:box/adr/edit"]["calls"], table["call:box/adr/edit"]["sessions"]), (1, 1))

    def test_exclude_session_removes_the_builders_rows(self):
        table = self.adoption("--exclude-session", "builder")
        self.assertEqual(table["call:box/bugs/close"]["calls"], 1)
        self.assertEqual(table["call:box/bugs/close"]["failure"], 1)
        self.assertEqual(table["call:box/bugs/close"]["sessions"], 1)

    def test_a_unit_used_only_by_an_excluded_session_is_absent(self):
        self.assertNotIn("call:box/adr/edit", self.adoption("--exclude-session", "builder"))
        self.assertEqual(self.adoption("--exclude-session", "builder", "--exclude-session", "other"), {})

    def test_since_is_a_utc_lower_bound_that_includes_its_own_second(self):
        table = self.adoption("--since", "2026-11-23 10:00:03.000")
        self.assertEqual(table["call:box/bugs/close"]["calls"], 2)
        self.assertEqual(table["call:box/bugs/close"]["first"], "2026-11-23 10:00:03.000")

    def test_nested_rows_are_not_counted_as_uses(self):
        self.db.add("call:box", "success", input_json=box_input("bugs", "edit"), cc="builder",
                    started="2026-11-23 11:00:01.000", called="2026-11-23 11:00:02.000")
        self.db.add("call:box", "success", input_json=box_input("bugs", "provenance"), cc="builder",
                    started="2026-11-23 11:00:00.000", called="2026-11-23 11:00:03.000")
        table = self.adoption()
        self.assertEqual(table["call:box/bugs/provenance"]["calls"], 1)
        self.assertNotIn("call:box/bugs/edit", table)

    def test_first_and_last_use_follow_the_timestamps_not_the_row_order(self):
        close = box_input("bugs", "close")
        self.db.add("call:box", "success", input_json=close, called="2026-11-23 09:00:00.000", cc="other")
        self.db.add("call:box", "success", input_json=close, called="2026-11-23 12:00:00.000", cc="other")
        self.db.add("call:box", "success", input_json=close, called="2026-11-23 10:30:00.000", cc="other")
        row = self.adoption()["call:box/bugs/close"]
        self.assertEqual((row["first"], row["last"]),
                         ("2026-11-23 09:00:00.000", "2026-11-23 12:00:00.000"))


    def test_adoption_without_rows_door_is_refused(self):
        result = self.run_probe("--adoption")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("--rows door", result.stderr)

    def test_adoption_text_table_names_the_units(self):
        result = subprocess.run(
            [sys.executable, "-I", str(PROBE), "--db", str(self.db.path), "--rows", "door", "--adoption"],
            capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("call:box/bugs/close", result.stdout)
        self.assertIn("conversations", result.stdout)
def utc_stamp(days_ago=0):
    moment = datetime.now(timezone.utc) - timedelta(days=days_ago)
    return moment.strftime("%Y-%m-%d %H:%M:%S.000")


class ReviewFixTests(unittest.TestCase):
    """Findings of the whole-branch review: each test names the wrong number it prevents."""

    @classmethod
    def setUpClass(cls):
        cls.probe = load_probe()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = DoorDb(self.tmp.name)

    def run_probe(self, *args):
        return subprocess.run(
            [sys.executable, "-I", str(PROBE), "--db", str(self.db.path), *args],
            capture_output=True, text=True, timeout=30)

    def json_of(self, *args):
        result = self.run_probe("--json", *args)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    # Important 1: a call with no cc_session_id is not a conversation.
    def test_a_call_with_no_conversation_is_not_counted_as_a_conversation(self):
        find = json.dumps({"action": "find"})
        for second in ("01", "02", "03"):
            self.db.add("call:doc", "success", input_json=find, cc=None,
                        called=f"2026-11-23 10:00:{second}.000")
        self.db.add("call:doc", "success", input_json=find, cc="real",
                    called="2026-11-23 10:00:04.000")
        row = {x["unit"]: x for x in self.json_of("--rows", "door", "--adoption")["adoption"]}["call:doc/find"]
        self.assertEqual((row["calls"], row["sessions"], row["no_conversation"]), (4, 1, 3))

    def test_the_door_report_and_its_text_say_how_many_calls_have_no_conversation(self):
        find = json.dumps({"action": "find"})
        self.db.add("call:doc", "success", input_json=find, cc=None)
        self.assertEqual(self.json_of("--rows", "door")["no_conversation_calls"], 1)
        text = self.run_probe("--rows", "door").stdout
        self.assertIn("no cc_session_id", text)

    # Minor 1, graded Important: the recorder stores a bare `exit code 2` when the message is empty.
    def test_a_bare_exit_code_2_is_a_refusal_and_has_no_message(self):
        self.assertEqual(self.probe.door_class("error", "exit code 2"), "refusal")
        self.assertEqual(self.probe.door_class("error", "exit code 20"), "failure")
        self.assertEqual(self.probe.door_message("exit code 2", None), "")

    # Important 3: repeats and recovery are per unit and class, not one `<unclassified>` row.
    def test_repeat_and_recovery_tables_are_per_unit_and_class(self):
        edit, close = box_input("adr", "edit"), box_input("bugs", "close")
        self.db.add("call:box", "error", "exit code 2: same", edit, called="2026-11-23 10:00:01.000")
        self.db.add("call:box", "error", "exit code 2: same", edit, called="2026-11-23 10:00:02.000")
        self.db.add("call:box", "error", "exit code 1: crash", close, called="2026-11-23 10:00:03.000")
        report = self.json_of("--rows", "door")
        self.assertEqual({x["err_family"] for x in report["immediate_repeat"]},
                         {"call:box/adr/edit [refusal]", "call:box/bugs/close [failure]"})
        self.assertEqual({x["err_family"] for x in report["calls_to_recovery"]},
                         {"call:box/adr/edit [refusal]", "call:box/bugs/close [failure]"})

    # Important 4: a fix that turns crashes into refusals must show in the split.
    def test_door_split_reports_refusals_and_failures_apart(self):
        close = box_input("bugs", "close")
        for i in range(30):
            crash = i < 3
            self.db.add("call:box", "error" if crash else "success",
                        "exit code 1: crash" if crash else None, close,
                        called=f"2026-11-22 10:{i:02d}:00.000")
        for i in range(30):
            refused = i < 3
            self.db.add("call:box", "error" if refused else "success",
                        "exit code 2: refused" if refused else None, close,
                        called=f"2026-11-23 10:{i:02d}:00.000")
        r = self.json_of("--rows", "door", "--split-at", "2026-11-23 00:00:00")
        self.assertEqual(r["class_split"]["before"],
                         {"ok": 27, "refusal": 0, "failure": 3, "other": 0})
        self.assertEqual(r["class_split"]["after"],
                         {"ok": 27, "refusal": 3, "failure": 0, "other": 0})

    def test_mcp_split_has_no_class_split(self):
        split_fixture(self.db)
        self.assertNotIn("class_split", self.json_of("--split-at", "2026-11-23 00:00:00"))

    # Minor 3, graded Important: a filter that is ignored must say so, not return all rows.
    def test_door_only_flags_without_their_mode_are_refused(self):
        for flags in (["--since", "2026-11-23 10:00:00"], ["--exclude-session", "x"]):
            result = self.run_probe("--rows", "door", *flags)
            self.assertNotEqual(result.returncode, 0, flags)
            self.assertIn("--adoption", result.stderr)
        for flags in (["--unit", "call:box/"], ["--include-nested"]):
            result = self.run_probe(*flags)
            self.assertNotEqual(result.returncode, 0, flags)
            self.assertIn("--rows door", result.stderr)

    # Mutation survivors of the review (M7, M12, M5, M2).
    def test_the_unit_filter_applies_after_nesting_is_decided(self):
        self.db.add("call:doc", "success", input_json=json.dumps({"action": "get"}),
                    started="2026-11-23 10:00:01.000", called="2026-11-23 10:00:02.000")
        self.db.add("call:box", "success", input_json=box_input("bugs", "provenance"),
                    started="2026-11-23 10:00:00.000", called="2026-11-23 10:00:03.000")
        rows = self.probe.load_rows(self.db.path, None, "sid", rows="door", unit="call:doc/")
        self.assertEqual(rows, [])

    def test_days_limits_door_rows(self):
        self.db.add("call:box", "success", input_json=box_input("bugs", "close"), called=utc_stamp(10))
        self.db.add("call:box", "success", input_json=box_input("bugs", "close"), called=utc_stamp(0))
        rows = self.probe.load_rows(self.db.path, 1, "sid", rows="door")
        self.assertEqual(len(rows), 1)

    def test_a_row_with_no_cc_session_id_keys_on_its_process(self):
        self.db.add("call:doc", "success", input_json=json.dumps({"action": "find"}), cc=None,
                    session="door-4242")
        rows = self.probe.load_rows(self.db.path, None, "sid", rows="door")
        self.assertEqual([r["skey"] for r in rows], ["door-4242"])

    def test_the_project_path_becomes_project_when_the_db_is_in_a_codescout_dir(self):
        root = Path(self.tmp.name).resolve()
        (root / ".codescout").mkdir()
        db = DoorDb(root / ".codescout")
        db.add("call:box", "error", f"exit code 1: no file {root}/docs/x.md",
               box_input("bugs", "close"))
        rows = self.probe.load_rows(db.path, None, "sid", rows="door")
        self.assertEqual(rows[0]["error_msg"], "no file <project>/docs/x.md")

class ExitColumnTests(unittest.TestCase):
    """The class comes from `command_exit` when a row has one, else from the stored text."""

    @classmethod
    def setUpClass(cls):
        cls.probe = load_probe()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def test_door_class_prefers_the_exit_and_falls_back_to_the_text(self):
        door_class = self.probe.door_class
        self.assertEqual(door_class("error", "no prefix", 2), "refusal")
        self.assertEqual(door_class("error", "exit code 2: x", 1), "failure")  # the column wins
        self.assertEqual(door_class("error", "exit code 2: x", None), "refusal")  # text fallback
        self.assertEqual(door_class("error", "x", 20), "failure")
        self.assertEqual(door_class("success", None, 0), "ok")
        self.assertEqual(door_class("error", "x", 0), "failure")  # the outcome wins over the exit
        self.assertEqual(door_class("pending_ack", None, 0), "other")

    def test_the_class_comes_from_command_exit_when_the_row_has_one(self):
        db = DoorDb(self.tmp.name)
        db.add("call:box", "error", "boom", box_input("bugs", "close"), exit_code=2)
        db.add("call:box", "error", "boom", box_input("bugs", "close"), exit_code=1,
               called="2026-11-23 10:00:02.000")
        rows = self.probe.load_rows(db.path, None, "sid", rows="door")
        self.assertEqual([r["cls"] for r in rows], ["refusal", "failure"])

    def test_a_row_before_the_column_still_reads_the_text(self):
        db = DoorDb(self.tmp.name, exit_column=False)
        db.add("call:box", "error", "exit code 2: x", box_input("bugs", "close"))
        rows = self.probe.load_rows(db.path, None, "sid", rows="door")
        self.assertEqual([r["cls"] for r in rows], ["refusal"])

    def test_door_rows_do_not_enter_the_mcp_only_sections(self):
        def sections(with_door):
            db_dir = Path(self.tmp.name) / ("a" if with_door else "b")
            db_dir.mkdir()
            db = DoorDb(db_dir)
            db.add("run_command", "success", called="2026-11-23 10:00:05.000",
                   exit_code=1, client="claude-code")
            if with_door:
                db.add("call:box", "error", "exit code 1: x", box_input("bugs", "close"),
                       exit_code=1, client="door")
            result = subprocess.run(
                [sys.executable, "-I", str(PROBE), "--db", str(db.path), "--json"],
                capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = json.loads(result.stdout)
            return (report["run_command_failures_recorded_as_success"], report["by_client"])
        self.assertEqual(sections(True), sections(False))


class DoorClientAndSessionKeyTests(unittest.TestCase):
    """Client-label filtering, door client breakdown, and MCP parent session-key verification."""

    @classmethod
    def setUpClass(cls):
        cls.probe = load_probe()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = DoorDb(self.tmp.name)

    def run_probe(self, *args):
        return subprocess.run(
            [sys.executable, "-I", str(PROBE), "--db", str(self.db.path), *args],
            capture_output=True, text=True, timeout=30)

    def test_client_filter_flags_require_rows_door(self):
        for flags in (
            ["--client", "door:claude-code"],
            ["--exclude-client", "ext-poller"],
            ["--agents-only"],
        ):
            result = self.run_probe(*flags)
            self.assertNotEqual(result.returncode, 0, flags)
            self.assertIn("--rows door", result.stderr)

    def test_agents_only_and_exclude_client_isolate_external_poller_and_hook_rows(self):
        # 1 real agent call, 1 legacy agent call, 1 hook call (with session), 1 external poller call (with session), 1 null-session poller call.
        self.db.add("call:box", "success", input_json=box_input("bugs", "list"),
                    cc="sess-a", client="door:claude-code", called="2026-12-24 10:00:01.000")
        self.db.add("call:box", "success", input_json=box_input("bugs", "show"),
                    cc="sess-b", client="door", called="2026-12-24 10:00:02.000")
        self.db.add("call:box", "success",
                    input_json=json.dumps({"key": None, "verb": "open", "args": [], "caller": "hook"}),
                    cc="sess-a", client="door:hook", called="2026-12-24 10:00:03.000")
        self.db.add("call:box", "success", input_json=box_input("runtime/work-streams", "list"),
                    cc="sess-c", client="ext-poller", called="2026-12-24 10:00:04.000")
        self.db.add("call:box", "success", input_json=box_input("runtime/work-streams", "list"),
                    cc=None, client="ext-poller", called="2026-12-24 10:00:05.000")
        # Non-`"hook"` helper/external `door:*` label with ambient session must NOT count as agent.
        self.db.add("call:doc", "success", input_json=json.dumps({"action": "find"}),
                    cc="sess-a", client="door:poller",
                    started="2026-12-24 10:00:00.000", called="2026-12-24 10:00:10.000")
        # Real agent call whose interval overlaps the `door:poller` call above must NOT be dropped as
        # `nested` when `--agents-only` or `--exclude-client door:poller` runs!
        self.db.add("call:doc", "success", input_json=json.dumps({"action": "get"}),
                    cc="sess-a", client="door:claude-code",
                    started="2026-12-24 10:00:06.000", called="2026-12-24 10:00:07.000")

        all_report = json.loads(self.run_probe("--rows", "door", "--json").stdout)
        self.assertEqual(all_report["calls"], 6)
        clients_map = {c["client"]: c for c in all_report["door_clients"]}
        self.assertEqual(clients_map["ext-poller"],
                         {"client": "ext-poller", "calls": 2, "sessions": 1, "no_conversation": 1})
        self.assertEqual(clients_map["door:claude-code"],
                         {"client": "door:claude-code", "calls": 1, "sessions": 1, "no_conversation": 0})

        agents_report = json.loads(
            self.run_probe("--rows", "door", "--agents-only", "--json").stdout
        )
        self.assertEqual(agents_report["calls"], 3)
        self.assertEqual(
            {r["unit"] for r in agents_report["class_table"]},
            {"call:box/bugs/list", "call:box/bugs/show", "call:doc/get"},
        )

        # `--adoption` applies `--exclude-session` and `--since` to `door_clients` as well as `adoption`.
        adopt_scoped = json.loads(
            self.run_probe(
                "--rows", "door", "--agents-only", "--adoption",
                "--exclude-session", "sess-a", "--since", "2026-12-24 10:00:02.000", "--json",
            ).stdout
        )
        self.assertEqual(
            adopt_scoped["door_clients"],
            [{"client": "door", "calls": 1, "sessions": 1, "no_conversation": 0}],
        )

        excluded_report = json.loads(
            self.run_probe(
                "--rows", "door",
                "--exclude-client", "ext-poller", "--exclude-client", "door:poller", "--json",
            ).stdout
        )
        self.assertEqual(excluded_report["calls"], 4)

        only_poller = json.loads(
            self.run_probe("--rows", "door", "--client", "ext-poller", "--json").stdout
        )
        self.assertEqual(only_poller["calls"], 2)

    def test_verify_door_session_key_checks_mcp_parent_agreement_and_excludes_env_overrides(self):
        # Parent 1: subagent `root-1/agent-a` runs `codescout box bugs list`; child has `root-1`.
        self.db.add("run_command", "success",
                    input_json=json.dumps({"command": "codescout box bugs list"}),
                    cc="root-1/agent-a", session="mcp-1", client="claude-code",
                    started="2026-12-24 10:00:00.000", called="2026-12-24 10:00:05.000")
        self.db.add("call:box", "success", input_json=box_input("bugs", "list"),
                    cc="root-1", client="door:claude-code",
                    started="2026-12-24 10:00:01.000", called="2026-12-24 10:00:02.000")

        # Parent 2: exact match (`root-2` == `root-2`).
        self.db.add("run_command", "success",
                    input_json=json.dumps({"command": "codescout call doc '{}'"}),
                    cc="root-2", session="mcp-2", client="claude-code",
                    started="2026-12-24 10:01:00.000", called="2026-12-24 10:01:04.000")
        self.db.add("call:doc", "success", input_json=json.dumps({"action": "find"}),
                    cc="root-2", client="door:claude-code",
                    started="2026-12-24 10:01:01.000", called="2026-12-24 10:01:02.000")

        # Parent 3: explicit shell override `CLAUDE_CODE_SESSION_ID=probe-id` -> excluded.
        self.db.add("run_command", "success",
                    input_json=json.dumps({"command": "CLAUDE_CODE_SESSION_ID=probe-id codescout box list"}),
                    cc="root-2", session="mcp-2", client="claude-code",
                    started="2026-12-24 10:02:00.000", called="2026-12-24 10:02:04.000")
        self.db.add("call:box", "success", input_json=box_input(None, "list"),
                    cc="probe-id", client="door:claude-code",
                    started="2026-12-24 10:02:01.000", called="2026-12-24 10:02:02.000")

        # Door child with no enclosing MCP `run_command` (e.g. native Bash).
        self.db.add("call:box", "success", input_json=box_input("bugs", "open"),
                    cc="root-3", client="door:claude-code",
                    started="2026-12-24 10:03:01.000", called="2026-12-24 10:03:02.000")
        # External poller / `door:hook` child overlapping Parent 1 must NOT count as a mismatch!
        self.db.add("call:doc", "success", input_json=json.dumps({"action": "find"}),
                    cc="unrelated-sess", client="ext-poller",
                    started="2026-12-24 10:00:02.500", called="2026-12-24 10:00:03.500")
        self.db.add("call:doc", "success", input_json=json.dumps({"action": "find"}),
                    cc="unrelated-sess", client="door:hook",
                    started="2026-12-24 10:00:03.600", called="2026-12-24 10:00:04.000")

        sk = self.probe.verify_door_session_key(self.db.path)
        self.assertTrue(sk["available"])
        self.assertEqual(sk["sole_mcp_parent"], 2)
        self.assertEqual(sk["agree_root_session"], 2)
        self.assertEqual(sk["agree_exact"], 1)
        self.assertEqual(sk["agree_root_pct"], 100.0)
        self.assertEqual(sk["env_override_excluded"], 1)
        self.assertEqual(sk["no_mcp_parent"], 1)


if __name__ == "__main__":
    unittest.main()
