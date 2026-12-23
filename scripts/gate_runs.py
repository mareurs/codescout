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
  tier=ram|disk|none base=experiments behind=N|none ahead=N|none exit_python= exit_fmt= exit_clippy=
  exit_default= fmt_state= seconds_total= seconds_python= seconds_fmt= seconds_clippy= seconds_default=

`pid` is the gate's own, so it pairs the line with the `lease` and `end` lines of the same run. `behind` and `ahead`
are `git rev-list --left-right --count experiments...HEAD`, read before the lanes ran: the commits of `experiments`
HEAD lacks, and the commits HEAD has beyond it. They are `none` when `experiments` or HEAD is missing.

What the count is, and what it is not:

  - A "first run" is the first result of one (checkout, head) in a LINKED worktree. A rerun on the same head is a
    repeat of a red, or a flake.
  - A first run is NOT always an integration gate. Sessions gate a linked worktree before they rebase it, and the log
    of 2026-11-22 held 42 first runs where the rule allows one per integration. An "integration candidate" is a first
    run with behind 0 and ahead above 0: the position that docs/RELEASE.md § Integrating a Branch step 2 names. It is
    a candidate, not proof, because a branch rebased and gated again without merging looks the same. A line from
    before gate.sh wrote the position counts under "no position recorded".
  - It cannot tell a red of the code from a red of the machine. A full disk or a lock that timed out under load
    gives exit 100 like a failing assertion. The cause of each red is read from the gate's own output, by a person.
  - Only finished runs leave a line. A gate killed before its summary leaves none, so the count is a lower bound.
  - The log is per machine, is not rotated, and is off with CODESCOUT_GATE_POOL_LOG=off. A run on another machine
    or with the log off is not counted.

  gate_runs.py [--log PATH] [--kind main|linked] [--json] [--last-green]
"""
import argparse
import json
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gate_pool_log as gpl  # noqa: E402

LANES = ("python", "fmt", "clippy", "default")
# A lane the gate no longer runs. A row written when it did still holds its exit, and a red there stays red.
OLD_LANES = ("lean",)


def parse_results(lines):
    """The gate result rows of an iterable of log lines. A line that is not one, or is damaged, is skipped."""
    rows = []
    for line in lines:
        fields = dict(gpl.split_fields(line))
        if fields.get("event") != "result" or fields.get("who") != "gate.sh":
            continue
        try:
            lanes = LANES + tuple(lane for lane in OLD_LANES if f"exit_{lane}" in fields)
            exits = {lane: int(fields[f"exit_{lane}"]) for lane in lanes}
            seconds = {"total": int(fields["seconds_total"])}
            for lane in lanes:
                if f"seconds_{lane}" in fields:
                    seconds[lane] = int(fields[f"seconds_{lane}"])
        except (KeyError, ValueError):
            continue
        dirty = fields.get("dirty_tracked", "")
        behind, ahead = fields.get("behind", ""), fields.get("ahead", "")
        rows.append({
            "ts": fields.get("ts", ""),
            "kind": fields.get("kind", ""),
            "checkout": fields.get("checkout", ""),
            "head": fields.get("head", ""),
            "pid": fields.get("pid", ""),
            "tier": fields.get("tier", ""),
            "fmt_state": fields.get("fmt_state", ""),
            "dirty_tracked": int(dirty) if dirty.isdigit() else None,
            "base": fields.get("base", ""),
            "behind": int(behind) if behind.isdigit() else None,
            "ahead": int(ahead) if ahead.isdigit() else None,
            "check_only": fields.get("check_only", ""),
            "exits": exits,
            "seconds": seconds,
            "failed": fields.get("failed", ""),
        })
    return rows


def red_lanes(row):
    """The lanes of one row whose exit is not 0, in lane order."""
    return [lane for lane, code in row["exits"].items() if code != 0]


def last_green(rows):
    """The newest row that vouches for the tree of its own head, or None.

    It needs every lane at exit 0, a full run (not --check), a clean tracked tree (so `head` is the tree that was
    tested) and a head. The log is in write order, so the last such row is the newest. scripts/rb.sh asks for it
    to say whether Rust changed since the last green gate (docs/RELEASE.md § The gate runs once per release)."""
    for row in reversed(rows):
        if (not red_lanes(row) and row["check_only"] == "0" and row["dirty_tracked"] == 0
                and row["head"] not in ("", "none")):
            return row
    return None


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


def mark_positions(rows):
    """Set row["position"] for a linked row: where HEAD stood against the integration branch when the run began.

    "integration": rebased onto the tip (behind 0) with commits of its own (ahead above 0), the position of the
    gate that docs/RELEASE.md § Integrating a Branch step 2 names. "behind": the tip held commits HEAD lacked, so
    the run came before the rebase. "level": nothing ahead, nothing to integrate. "unknown": the line has no
    position (a line from before gate.sh wrote it, or no `experiments` branch in that checkout). None for any other
    kind of row. It is a candidate and not proof: a branch rebased and gated again without merging looks the same."""
    for row in rows:
        if row["kind"] != "linked":
            row["position"] = None
        elif row["behind"] is None or row["ahead"] is None:
            row["position"] = "unknown"
        elif row["behind"] > 0:
            row["position"] = "behind"
        else:
            row["position"] = "integration" if row["ahead"] > 0 else "level"
    return rows


def summarize(rows):
    mark_first_runs(rows)
    mark_positions(rows)
    red = [r for r in rows if red_lanes(r)]
    by_kind = {}
    for r in rows:
        k = by_kind.setdefault(r["kind"], {"runs": 0, "red": 0})
        k["runs"] += 1
        k["red"] += 1 if red_lanes(r) else 0
    first = [r for r in rows if r["first_run"] is True]
    again = [r for r in rows if r["first_run"] is False]
    candidates = [r for r in first if r["position"] == "integration"]
    totals = [r["seconds"]["total"] for r in rows]
    return {
        "runs": len(rows),
        "green": len(rows) - len(red),
        "red": len(red),
        "by_kind": by_kind,
        "first_runs": {"runs": len(first), "red": sum(1 for r in first if red_lanes(r))},
        "integration_candidates": {
            "runs": len(candidates),
            "red": sum(1 for r in candidates if red_lanes(r)),
            "before_rebase": sum(1 for r in first if r["position"] == "behind"),
            "level": sum(1 for r in first if r["position"] == "level"),
            "unknown": sum(1 for r in first if r["position"] == "unknown"),
        },
        "reruns": {"runs": len(again), "green": sum(1 for r in again if not red_lanes(r))},
        "median_total_s": statistics.median(totals) if totals else None,
    }


def render_row(row):
    lanes = ",".join(red_lanes(row)) or "green"
    minutes = row["seconds"]["total"] / 60
    first = {True: "first", False: "rerun", None: "-"}[row.get("first_run")]
    position = row.get("position") or "-"
    return (f"{row['ts']}  {row['kind']:6s}  {row['checkout']}  {row['head'][:9]}  "
            f"{minutes:5.1f} min  {first:5s}  {position:11s}  {lanes}"
            + (f"  failed: {row['failed']}" if row.get("failed") else ""))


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
    c = summary["integration_candidates"]
    out.append(f"  of them integration candidates (rebased on the tip, commits ahead): {c['runs']}, red: {c['red']}; "
               f"before the rebase: {c['before_rebase']}, level with the tip: {c['level']}, "
               f"no position recorded: {c['unknown']}")
    out.append(f"reruns of a head already run: {a['runs']}, green: {a['green']}")
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(description="Read the gate's result lines from the pool log.")
    ap.add_argument("--log", help="the pool log (default: the one gate.sh writes)")
    ap.add_argument("--kind", choices=("main", "linked"), help="keep only runs of this kind of checkout")
    ap.add_argument("--json", action="store_true", help="print one JSON object: the runs and the summary")
    ap.add_argument("--last-green", action="store_true",
                    help="print only the head of the newest full green run on a clean tree; exit 1 and print nothing if there is none")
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
    if args.last_green:
        row = last_green(rows)
        if row is None:
            return 1
        print(row["head"])
        return 0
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
