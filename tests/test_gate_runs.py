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

LANES = ("python", "fmt", "clippy", "default")


def result_line(checkout="/w/a", head="h1", kind="linked", who="gate.sh", total=500, behind=None, ahead=None, failed=None,
                dirty=None, check_only=None, **exits):
    """One result line, written with the pool log's own formatter, so the format is the writer's.

    `behind` and `ahead` are written only when given: a line from before gate.sh wrote them has neither."""
    fields = [("who", who), ("pid", "100"), ("checkout", checkout), ("kind", kind), ("head", head)]
    if dirty is not None:
        fields += [("dirty_tracked", dirty)]
    if check_only is not None:
        fields += [("check_only", check_only)]
    if behind is not None:
        fields += [("base", "experiments"), ("behind", behind), ("ahead", ahead)]
    fields += [(f"exit_{lane}", exits.get(lane, 0)) for lane in LANES]
    fields += [("seconds_total", total)] + [(f"seconds_{lane}", 10) for lane in LANES]
    if failed is not None:
        fields += [("failed", failed)]
    return gpl.format_line("result", fields)


class Parse(unittest.TestCase):
    def test_the_failed_names_of_a_red_run_are_read_and_a_line_without_them_has_none(self):
        names = "default: FAIL codescout::lib a::b | default: error[E0432]: unresolved import `x`"
        rows = gate_runs.parse_results([result_line(head="h1", failed=names, default=100), result_line(head="h2", default=100)])
        self.assertEqual(rows[0]["failed"], names)
        self.assertEqual(rows[1]["failed"], "")

    def test_a_row_prints_the_failed_names_only_when_it_has_them(self):
        rows = gate_runs.parse_results([result_line(head="h1", failed="default: FAIL x::y", default=100), result_line(head="h2", default=100)])
        self.assertTrue(gate_runs.render_row(rows[0]).endswith("failed: default: FAIL x::y"))
        self.assertNotIn("failed:", gate_runs.render_row(rows[1]))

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
        (row,) = gate_runs.parse_results([result_line(default=100, clippy=101)])
        self.assertEqual(row["exits"]["default"], 100)
        self.assertEqual(row["seconds"]["total"], 500)
        self.assertEqual(gate_runs.red_lanes(row), ["clippy", "default"])

    def test_a_row_of_a_gate_that_had_a_lean_lane_keeps_that_lane_red(self):
        old = result_line().replace("exit_default=0", "exit_lean=100 exit_default=0")
        (row,) = gate_runs.parse_results([old])
        self.assertEqual(gate_runs.red_lanes(row), ["lean"])

    def test_a_green_row_has_no_red_lane(self):
        (row,) = gate_runs.parse_results([result_line()])
        self.assertEqual(gate_runs.red_lanes(row), [])

    def test_a_line_with_a_non_integer_exit_is_skipped_and_the_rest_are_read(self):
        bad = result_line().replace("exit_default=0", "exit_default=oops")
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
            result_line(checkout="/w/a", head="h1", default=100),   # first run of a/h1: red
            result_line(checkout="/w/a", head="h1"),             # rerun of the same head: green
            result_line(checkout="/w/b", head="h2"),             # first run of b/h2: green
        )
        s = gate_runs.summarize(rows)
        self.assertEqual(s["first_runs"], {"runs": 2, "red": 1})
        self.assertEqual(s["reruns"], {"runs": 1, "green": 1})

    def test_a_new_head_in_the_same_checkout_is_a_first_run_again(self):
        rows = self.rows(result_line(head="h1"), result_line(head="h2", default=1))
        self.assertEqual(gate_runs.summarize(rows)["first_runs"], {"runs": 2, "red": 1})
    def test_a_rerun_that_is_still_red_is_not_counted_green(self):
        rows = self.rows(result_line(default=1), result_line(default=1), result_line())
        s = gate_runs.summarize(rows)
        self.assertEqual(s["first_runs"], {"runs": 1, "red": 1})
        self.assertEqual(s["reruns"], {"runs": 2, "green": 1})

    def test_main_checkout_runs_do_not_enter_the_first_run_count(self):
        rows = self.rows(result_line(kind="main", checkout="/w/m", head="m1", default=1),
                         result_line(kind="linked", head="h1"))
        s = gate_runs.summarize(rows)
        self.assertEqual(s["first_runs"], {"runs": 1, "red": 0})
        self.assertEqual(s["by_kind"], {"main": {"runs": 1, "red": 1}, "linked": {"runs": 1, "red": 0}})

    def test_totals_and_median_seconds(self):
        rows = self.rows(result_line(total=300), result_line(head="h2", total=500, default=1),
                         result_line(head="h3", total=900))
        s = gate_runs.summarize(rows)
        self.assertEqual((s["runs"], s["red"], s["green"]), (3, 1, 2))
        self.assertEqual(s["median_total_s"], 500)

    def test_an_empty_population_has_no_median_and_zero_runs(self):
        s = gate_runs.summarize([])
        self.assertEqual((s["runs"], s["median_total_s"]), (0, None))


class Position(unittest.TestCase):
    """Where a linked run stood against `experiments`: the signal that tells an integration gate from the rest."""

    def positions(self, *lines):
        rows = gate_runs.parse_results(list(lines))
        gate_runs.summarize(rows)
        return [r["position"] for r in rows]

    def test_rebased_on_the_tip_with_commits_ahead_is_an_integration_candidate(self):
        self.assertEqual(self.positions(result_line(behind=0, ahead=3)), ["integration"])

    def test_a_tip_with_commits_the_head_lacks_is_a_run_before_the_rebase(self):
        self.assertEqual(self.positions(result_line(behind=2, ahead=3)), ["behind"])

    def test_nothing_ahead_is_level_and_not_a_candidate(self):
        self.assertEqual(self.positions(result_line(behind=0, ahead=0)), ["level"])

    def test_a_line_without_a_position_is_unknown_and_never_a_candidate(self):
        self.assertEqual(self.positions(result_line()), ["unknown"])
        bad = result_line(behind=0, ahead=1).replace("behind=0", "behind=none")
        self.assertEqual(self.positions(bad), ["unknown"])

    def test_a_main_checkout_row_has_no_position(self):
        self.assertEqual(self.positions(result_line(kind="main", behind=0, ahead=1)), [None])

    def test_the_summary_counts_first_runs_by_position_and_names_the_red_candidates(self):
        rows = gate_runs.parse_results([
            result_line(checkout="/w/a", head="h1", behind=0, ahead=1, default=1),   # candidate, red
            result_line(checkout="/w/a", head="h1", behind=0, ahead=1),           # rerun: not counted again
            result_line(checkout="/w/b", head="h2", behind=0, ahead=2),           # candidate, green
            result_line(checkout="/w/c", head="h3", behind=4, ahead=1, default=1),   # before the rebase
            result_line(checkout="/w/d", head="h4", behind=0, ahead=0),           # level
            result_line(checkout="/w/e", head="h5"),                              # no position
        ])
        c = gate_runs.summarize(rows)["integration_candidates"]
        self.assertEqual(c, {"runs": 2, "red": 1, "before_rebase": 1, "level": 1, "unknown": 1})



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
            result_line(checkout="/w/a", head="h1", default=100),
            result_line(checkout="/w/a", head="h1"),
            result_line(checkout="/w/b", head="h2"),
        ]) + "\n"

    def test_it_prints_a_row_per_run_with_its_red_lane_and_the_counts(self):
        r, _ = run_cli(log_text=self.text())
        self.assertEqual(r.returncode, 0, r.stderr)
        rows = [ln for ln in r.stdout.splitlines() if "/w/" in ln]
        self.assertEqual(len(rows), 3)
        self.assertIn("default", rows[0])
        self.assertIn("first runs of linked checkouts: 2, red: 1", r.stdout)
        self.assertIn("reruns of a head already run: 1", r.stdout)

    def test_json_prints_one_object_with_the_runs_and_the_summary(self):
        r, _ = run_cli("--json", log_text=self.text())
        self.assertEqual(r.returncode, 0, r.stderr)
        obj = json.loads(r.stdout)
        self.assertEqual(len(obj["runs"]), 3)
        self.assertEqual(obj["summary"]["first_runs"], {"runs": 2, "red": 1})
        self.assertEqual(obj["runs"][0]["red_lanes"], ["default"])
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


class LastGreen(unittest.TestCase):
    def green(self, head, **kw):
        return result_line(head=head, dirty=0, check_only=0, **kw)

    def head_of(self, *lines):
        row = gate_runs.last_green(gate_runs.parse_results(list(lines)))
        return None if row is None else row["head"]

    def test_the_newest_full_green_run_on_a_clean_tree_is_the_last_green(self):
        self.assertEqual(self.head_of(self.green("h1"), self.green("h2")), "h2")

    def test_a_red_run_after_a_green_one_leaves_the_green_one(self):
        self.assertEqual(self.head_of(self.green("h1"), self.green("h2", clippy=101)), "h1")

    def test_a_check_only_run_or_a_dirty_tree_or_no_head_is_not_a_green(self):
        self.assertIsNone(self.head_of(result_line(head="h1", dirty=0, check_only=1)))
        self.assertIsNone(self.head_of(result_line(head="h1", dirty=3, check_only=0)))
        self.assertIsNone(self.head_of(result_line(head="none", dirty=0, check_only=0)))

    def test_a_line_from_before_the_gate_wrote_those_fields_is_not_a_green(self):
        self.assertIsNone(self.head_of(result_line(head="h1")))

    def test_the_cli_prints_the_head_alone_and_exits_1_when_there_is_none(self):
        r, _ = run_cli("--last-green", log_text=self.green("h1") + "\n" + self.green("h2") + "\n")
        self.assertEqual((r.returncode, r.stdout), (0, "h2\n"))
        r, _ = run_cli("--last-green", log_text=result_line(head="h1", clippy=101, dirty=0, check_only=0) + "\n")
        self.assertEqual((r.returncode, r.stdout), (1, ""))


if __name__ == "__main__":
    unittest.main()
