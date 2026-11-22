"""The gate result reader: what a count of gate runs needs, read from the pool log.

Behavioral acceptance for scripts/gate_runs.py. gate.sh prints GATE EXITS and GATE SECONDS to stdout only,
so a red that scrolled away left no record (operator decision 2026-11-21, docs/RELEASE.md § Commit Discipline:
a linked worktree gates once, at integration, and nobody had a count of how often that gate is red). gate.sh now
appends one `result` line to the pool log; this reader turns the lines into rows and a count.

The shell half (the real gate.sh writing the line) is case Z of tests/gate-slot.sh.
Run it with `python3 -m pytest tests/test_gate_runs.py`.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"
sys.path.insert(0, str(SCRIPTS))
import gate_pool_log as gpl  # noqa: E402
import gate_runs  # noqa: E402

LANES = ("python", "fmt", "clippy", "lean", "default")


def result_line(checkout="/w/a", head="h1", kind="linked", who="gate.sh", total=500, **exits):
    """One result line, written with the pool log's own formatter, so the format is the writer's."""
    fields = [("who", who), ("pid", "100"), ("checkout", checkout), ("kind", kind), ("head", head)]
    fields += [(f"exit_{lane}", exits.get(lane, 0)) for lane in LANES]
    fields += [("seconds_total", total)] + [(f"seconds_{lane}", 10) for lane in LANES]
    return gpl.format_line("result", fields)


class Parse(unittest.TestCase):
    def test_only_gate_result_lines_are_read(self):
        lines = [
            gpl.format_line("lease", [("who", "gate.sh"), ("pid", "1")]),
            gpl.format_line("end", [("who", "gate.sh"), ("pid", "1"), ("duration_s", "480")]),
            result_line(who="with-slot.sh"),
            result_line(head="h-keep"),
        ]
        rows = gate_runs.parse_results(lines)
        self.assertEqual([r["head"] for r in rows], ["h-keep"])

    def test_exits_and_seconds_are_integers_and_a_red_lane_is_named(self):
        (row,) = gate_runs.parse_results([result_line(lean=100, clippy=101)])
        self.assertEqual(row["exits"]["lean"], 100)
        self.assertEqual(row["seconds"]["total"], 500)
        self.assertEqual(gate_runs.red_lanes(row), ["clippy", "lean"])

    def test_a_green_row_has_no_red_lane(self):
        (row,) = gate_runs.parse_results([result_line()])
        self.assertEqual(gate_runs.red_lanes(row), [])

    def test_a_line_with_a_non_integer_exit_is_skipped_and_the_rest_are_read(self):
        bad = result_line().replace("exit_lean=0", "exit_lean=oops")
        rows = gate_runs.parse_results([bad, result_line(head="h2")])
        self.assertEqual([r["head"] for r in rows], ["h2"])

    def test_a_blank_or_garbled_line_is_not_fatal(self):
        rows = gate_runs.parse_results(["", "garbage", "event=result", result_line(head="h3")])
        self.assertEqual([r["head"] for r in rows], ["h3"])


class Summary(unittest.TestCase):
    def rows(self, *lines):
        return gate_runs.parse_results(list(lines))

    def test_first_runs_are_counted_per_checkout_and_head_and_a_repeat_is_a_rerun(self):
        rows = self.rows(
            result_line(checkout="/w/a", head="h1", lean=100),   # first run of a/h1: red
            result_line(checkout="/w/a", head="h1"),             # rerun of the same head: green
            result_line(checkout="/w/b", head="h2"),             # first run of b/h2: green
        )
        s = gate_runs.summarize(rows)
        self.assertEqual(s["first_runs"], {"runs": 2, "red": 1})
        self.assertEqual(s["reruns"], {"runs": 1, "green": 1})

    def test_a_new_head_in_the_same_checkout_is_a_first_run_again(self):
        rows = self.rows(result_line(head="h1"), result_line(head="h2", lean=1))
        self.assertEqual(gate_runs.summarize(rows)["first_runs"], {"runs": 2, "red": 1})
    def test_a_rerun_that_is_still_red_is_not_counted_green(self):
        rows = self.rows(result_line(lean=1), result_line(lean=1), result_line())
        s = gate_runs.summarize(rows)
        self.assertEqual(s["first_runs"], {"runs": 1, "red": 1})
        self.assertEqual(s["reruns"], {"runs": 2, "green": 1})

    def test_main_checkout_runs_do_not_enter_the_first_run_count(self):
        rows = self.rows(result_line(kind="main", checkout="/w/m", head="m1", lean=1),
                         result_line(kind="linked", head="h1"))
        s = gate_runs.summarize(rows)
        self.assertEqual(s["first_runs"], {"runs": 1, "red": 0})
        self.assertEqual(s["by_kind"], {"main": {"runs": 1, "red": 1}, "linked": {"runs": 1, "red": 0}})

    def test_totals_and_median_seconds(self):
        rows = self.rows(result_line(total=300), result_line(head="h2", total=500, lean=1),
                         result_line(head="h3", total=900))
        s = gate_runs.summarize(rows)
        self.assertEqual((s["runs"], s["red"], s["green"]), (3, 1, 2))
        self.assertEqual(s["median_total_s"], 500)

    def test_an_empty_population_has_no_median_and_zero_runs(self):
        s = gate_runs.summarize([])
        self.assertEqual((s["runs"], s["median_total_s"]), (0, None))


def run_cli(*args, log_text=None):
    with tempfile.TemporaryDirectory() as d:
        log = Path(d) / "pool.log"
        if log_text is not None:
            log.write_text(log_text)
        argv = [sys.executable, "-I", str(SCRIPTS / "gate_runs.py"), "--log", str(log), *args]
        r = subprocess.run(argv, capture_output=True, text=True, env=dict(os.environ))
        return r, str(log)


class Cli(unittest.TestCase):
    def text(self):
        return "\n".join([
            result_line(checkout="/w/a", head="h1", lean=100),
            result_line(checkout="/w/a", head="h1"),
            result_line(checkout="/w/b", head="h2"),
        ]) + "\n"

    def test_it_prints_a_row_per_run_with_its_red_lane_and_the_counts(self):
        r, _ = run_cli(log_text=self.text())
        self.assertEqual(r.returncode, 0, r.stderr)
        rows = [ln for ln in r.stdout.splitlines() if "/w/" in ln]
        self.assertEqual(len(rows), 3)
        self.assertIn("lean", rows[0])
        self.assertIn("first runs of linked checkouts: 2, red: 1", r.stdout)
        self.assertIn("reruns of a head already run: 1", r.stdout)

    def test_json_prints_one_object_with_the_runs_and_the_summary(self):
        r, _ = run_cli("--json", log_text=self.text())
        self.assertEqual(r.returncode, 0, r.stderr)
        obj = json.loads(r.stdout)
        self.assertEqual(len(obj["runs"]), 3)
        self.assertEqual(obj["summary"]["first_runs"], {"runs": 2, "red": 1})
        self.assertEqual(obj["runs"][0]["red_lanes"], ["lean"])
        self.assertEqual(obj["runs"][1]["red_lanes"], [])
        self.assertEqual(obj["runs"][2]["red_lanes"], [])

    def test_a_log_with_no_result_line_says_what_it_looked_at_and_exits_0(self):
        r, log = run_cli(log_text=gpl.format_line("lease", [("who", "gate.sh")]) + "\n")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("no gate result line", r.stdout)
        self.assertIn(log, r.stdout)

    def test_a_missing_log_is_named_and_exits_2_without_a_traceback(self):
        r, log = run_cli()
        self.assertEqual(r.returncode, 2)
        self.assertIn(log, r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def test_kind_filters_the_rows_and_the_counts(self):
        text = self.text() + result_line(kind="main", checkout="/w/m", head="m1") + "\n"
        r, _ = run_cli("--kind", "main", log_text=text)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(len([ln for ln in r.stdout.splitlines() if "/w/" in ln]), 1)
        self.assertIn("runs: 1", r.stdout)


if __name__ == "__main__":
    unittest.main()
