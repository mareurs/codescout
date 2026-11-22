#!/usr/bin/env python3
"""Read the gate's result lines from the pool log: one row per gate run, and a count.

Why it exists: gate.sh printed GATE EXITS and GATE SECONDS to stdout only, so a red that scrolled away left no
record. The rule of 2026-11-21 (docs/RELEASE.md § Commit Discipline) is that a linked worktree commits on the
targeted tests and gates once, at integration. Nobody had a count of how often that gate is red, so nobody could
say whether the rule costs more than it saves. gate.sh now appends one line per finished run to the pool log
(scripts/gate_pool_log.py), and this reader counts them.

The line, written at the end of gate.sh (the contract between the two scripts, pinned by case Z of
tests/gate-slot.sh and by tests/test_gate_runs.py):

  event=result who=gate.sh pid= checkout= kind=main|linked head=<sha>|none dirty_tracked=N check_only=0|1
  tier=ram|disk|none exit_python= exit_fmt= exit_clippy= exit_lean= exit_default= fmt_state=
  seconds_total= seconds_python= seconds_fmt= seconds_clippy= seconds_lean= seconds_default=

`pid` is the gate's own, so it pairs the line with the `lease` and `end` lines of the same run.

What the count is, and what it is not:

  - A "first run" is the first result of one (checkout, head) in a LINKED worktree. Under the rule every gate run
    there is an integration gate or a rerun of one. A rerun on the same head is a repeat of a red, or a flake.
  - It cannot tell a red of the code from a red of the machine. A full disk or a lock that timed out under load
    gives exit 100 like a failing assertion. The cause of each red is read from the gate's own output, by a person.
  - Only finished runs leave a line. A gate killed before its summary leaves none, so the count is a lower bound.
  - The log is per machine, is not rotated, and is off with CODESCOUT_GATE_POOL_LOG=off. A run on another machine
    or with the log off is not counted.

  gate_runs.py [--log PATH] [--kind main|linked] [--json]
"""
import argparse
import json
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gate_pool_log as gpl  # noqa: E402

LANES = ("python", "fmt", "clippy", "lean", "default")


def parse_results(lines):
    """The gate result rows of an iterable of log lines. A line that is not one, or is damaged, is skipped."""
    rows = []
    for line in lines:
        fields = dict(gpl.split_fields(line))
        if fields.get("event") != "result" or fields.get("who") != "gate.sh":
            continue
        try:
            exits = {lane: int(fields[f"exit_{lane}"]) for lane in LANES}
            seconds = {"total": int(fields["seconds_total"])}
            for lane in LANES:
                if f"seconds_{lane}" in fields:
                    seconds[lane] = int(fields[f"seconds_{lane}"])
        except (KeyError, ValueError):
            continue
        dirty = fields.get("dirty_tracked", "")
        rows.append({
            "ts": fields.get("ts", ""),
            "kind": fields.get("kind", ""),
            "checkout": fields.get("checkout", ""),
            "head": fields.get("head", ""),
            "pid": fields.get("pid", ""),
            "tier": fields.get("tier", ""),
            "fmt_state": fields.get("fmt_state", ""),
            "dirty_tracked": int(dirty) if dirty.isdigit() else None,
            "check_only": fields.get("check_only", ""),
            "exits": exits,
            "seconds": seconds,
        })
    return rows


def red_lanes(row):
    """The lanes of one row whose exit is not 0, in lane order."""
    return [lane for lane in LANES if row["exits"][lane] != 0]


def mark_first_runs(rows):
    """Set row["first_run"]: True or False for a linked row, None for any other. Idempotent."""
    seen = set()
    for row in rows:
        if row["kind"] != "linked":
            row["first_run"] = None
            continue
        key = (row["checkout"], row["head"])
        row["first_run"] = key not in seen
        seen.add(key)
    return rows


def summarize(rows):
    mark_first_runs(rows)
    red = [r for r in rows if red_lanes(r)]
    by_kind = {}
    for r in rows:
        k = by_kind.setdefault(r["kind"], {"runs": 0, "red": 0})
        k["runs"] += 1
        k["red"] += 1 if red_lanes(r) else 0
    first = [r for r in rows if r["first_run"] is True]
    again = [r for r in rows if r["first_run"] is False]
    totals = [r["seconds"]["total"] for r in rows]
    return {
        "runs": len(rows),
        "green": len(rows) - len(red),
        "red": len(red),
        "by_kind": by_kind,
        "first_runs": {"runs": len(first), "red": sum(1 for r in first if red_lanes(r))},
        "reruns": {"runs": len(again), "green": sum(1 for r in again if not red_lanes(r))},
        "median_total_s": statistics.median(totals) if totals else None,
    }


def render_row(row):
    lanes = ",".join(red_lanes(row)) or "green"
    minutes = row["seconds"]["total"] / 60
    first = {True: "first", False: "rerun", None: "-"}[row.get("first_run")]
    return (f"{row['ts']}  {row['kind']:6s}  {row['checkout']}  {row['head'][:9]}  "
            f"{minutes:5.1f} min  {first:5s}  {lanes}")


def render_report(rows, summary):
    out = [render_row(r) for r in rows]
    median = summary["median_total_s"]
    out.append("")
    out.append(f"runs: {summary['runs']}, green: {summary['green']}, red: {summary['red']}"
               + (f", median total: {median / 60:.1f} min" if median is not None else ""))
    for kind, k in summary["by_kind"].items():
        out.append(f"  {kind}: runs {k['runs']}, red {k['red']}")
    f, a = summary["first_runs"], summary["reruns"]
    out.append(f"first runs of linked checkouts: {f['runs']}, red: {f['red']}")
    out.append(f"reruns of a head already run: {a['runs']}, green: {a['green']}")
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(description="Read the gate's result lines from the pool log.")
    ap.add_argument("--log", help="the pool log (default: the one gate.sh writes)")
    ap.add_argument("--kind", choices=("main", "linked"), help="keep only runs of this kind of checkout")
    ap.add_argument("--json", action="store_true", help="print one JSON object: the runs and the summary")
    args = ap.parse_args(argv)

    path = Path(args.log) if args.log else gpl.log_path()
    if path is None:
        print("gate_runs.py: no log path (CODESCOUT_GATE_POOL_LOG is off, or HOME is unset)", file=sys.stderr)
        return 2
    try:
        text = path.read_text(errors="replace")
    except OSError as e:
        print(f"gate_runs.py: cannot read {path}: {e}", file=sys.stderr)
        return 2

    lines = text.splitlines()
    rows = parse_results(lines)
    if args.kind:
        rows = [r for r in rows if r["kind"] == args.kind]
    summary = summarize(rows)
    if args.json:
        runs = [dict(r, red_lanes=red_lanes(r)) for r in rows]
        print(json.dumps({"runs": runs, "summary": summary}))
        return 0
    if not rows:
        of_kind = f" of kind {args.kind}" if args.kind else ""
        print(f"no gate result line{of_kind} in {path} ({len(lines)} lines read). gate.sh writes one per "
              "finished run, from the commit that added this reader; an earlier run, a run killed before its "
              "summary, a run with the log off and a run on another machine left none.")
        return 0
    print(render_report(rows, summary))
    return 0


if __name__ == "__main__":
    sys.exit(main())
