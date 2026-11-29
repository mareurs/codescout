#!/usr/bin/env python3
"""Do agents act on the anchored-specs lines, and how many live specs carry anchors?

Question (docs/superpowers/specs/2026-11-29-anchored-specs-design.md, "Measurement after the
build"): after codescout showed an agent a line about a spec, did that agent amend the spec or
re-anchor it, and what share of the live specs and plans has anchors?

WHAT EACH PREDICATE LITERALLY COUNTS
------------------------------------
delivery
    One (tool_calls row, ledger key) pair in `usage.db`'s `deliveries_json`, called on or after
    `--since` days before `--now`. Three kinds, by engine and key:
      push   engine `anchored-entries`, key `anchored:docs/superpowers/...`  (S3: a document rests on
             the file the call named). Box entries (`anchored:<box>/...`) are not counted.
      stale  engine `stale-anchors`, key `stale-anchors:<doc>|<state>`        (S5: anchors changed).
      teach  engine `anchor-teach`, key `anchor-teach:<doc>`                  (S6: no anchors).
    A key the ledger already held is not recorded again, so a delivery is a FIRST show to one agent.

followed
    A LATER row (higher id) of the SAME `session_id`, called within `--window` days of the
    delivery, that is
      edit    `edit_file`, `create_file` or `edit_code` whose input `path` is the document, or
      anchor  `run_command` whose input `command` holds `codescout anchors`, the document path and
              `--reaffirm` or `--anchor`.
    A kind counts a follow-up as: push -> edit or anchor; stale -> edit or anchor; teach -> anchor.

warned commit
    A non-merge commit of the current branch, committed on or after `--since`, for which
    `codescout anchor-gate --commit <sha> --json` names at least one warning (a live anchored
    document rests on code that commit removed). It is amended when a commit of the branch, that
    one included, touches a warned document within `--window` days of it. The replay uses the
    gate of the binary you pass, over today's rule, not the rule of the day.

share anchored
    Over the tracked Markdown files of `docs/superpowers/specs` and `plans` that
    `codescout anchors <doc> --json` reports `live`: those with at least one anchor, over all, per
    folder. A document with no `status:` is live, so the plans with no frontmatter are most of the
    plans denominator: read the two apart. It asks the binary, so it uses the one judge of
    liveness. It is a state now, not a series: keep the number each run.

BLIND SPOTS
-----------
* `followed` is relevance, not causation: an agent may have amended the spec anyway.
* It sees only calls routed through codescout. An edit by a native tool, a shell write or a
  repair by another session or by a person is invisible, so `followed` is a FLOOR.
* `session_id` is the client's; a row without one is never followed.
* A delivery older than `--window` days before `--now` has had less time to be followed: a recent
  window understates it. The probe prints the age of the newest delivery.
* A warned commit is replayed, not recorded: the gate's own run (a hook output) is not logged. A
  commit before the first anchored spec was never at risk, so the share of warned commits is
  small until the corpus grows. The replay scans every commit of the window: about 40 ms each.
* The `claim-decay` entries are read by hand: `codescout box quality/claim-decay list`.

Run: `python3 scripts/probe_anchored_specs.py [--since 30] [--window 7] [--json]`.
"""

import argparse
import datetime as dt
import json
import os
import sqlite3
import subprocess
import sys
from pathlib import Path

WRITE_TOOLS = ("edit_file", "create_file", "edit_code")
DOC_ROOTS = ("docs/superpowers/specs", "docs/superpowers/plans")


def _repo_root():
    """The repository root: `CODESCOUT_PROJECT`, else the git toplevel, never this file's path."""
    env = os.environ.get("CODESCOUT_PROJECT")
    if env:
        return Path(env)
    out = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True
    )
    return Path(out.stdout.strip())


def _parse_time(text):
    return dt.datetime.fromisoformat(text)


def _kind_and_doc(engine, key):
    if engine == "anchored-entries" and key.startswith("anchored:docs/superpowers/"):
        return "push", key[len("anchored:"):]
    if engine == "stale-anchors" and key.startswith("stale-anchors:"):
        return "stale", key[len("stale-anchors:"):].split("|")[0]
    if engine == "anchor-teach" and key.startswith("anchor-teach:"):
        return "teach", key[len("anchor-teach:"):]
    return None


def deliveries(conn, since):
    """Every delivery on or after `since` (a datetime): (kind, doc, session, id, at)."""
    rows = conn.execute(
        "SELECT id, called_at, session_id, deliveries_json FROM tool_calls "
        "WHERE called_at >= ? AND deliveries_json LIKE '%anchor%' ORDER BY id",
        (since.strftime("%Y-%m-%d %H:%M:%S"),),
    )
    for row_id, at, session, raw in rows:
        try:
            records = json.loads(raw)
        except (TypeError, ValueError):
            continue
        for rec in records:
            for key in rec.get("ledger_keys", []):
                found = _kind_and_doc(rec.get("engine", ""), key)
                if found:
                    yield found[0], found[1], session, row_id, _parse_time(at)


def _is_doc(path, doc):
    return isinstance(path, str) and (path == doc or path.endswith("/" + doc))


def _action(tool, raw_input, doc):
    """`edit`, `anchor` or None: what this call does to `doc`."""
    try:
        data = json.loads(raw_input or "{}")
    except ValueError:
        return None
    if tool in WRITE_TOOLS and _is_doc(data.get("path") or data.get("file_path"), doc):
        return "edit"
    command = data.get("command")
    if (
        tool == "run_command"
        and isinstance(command, str)
        and "codescout anchors" in command
        and doc in command
        and ("--reaffirm" in command or "--anchor" in command)
    ):
        return "anchor"
    return None


COUNTS = {"push": ("edit", "anchor"), "stale": ("edit", "anchor"), "teach": ("anchor",)}


def follow_up_report(conn, since, window_days):
    """`{kind: {"delivered": n, "followed": n}}`, per the predicates above."""
    found = list(deliveries(conn, since))
    sessions = sorted({s for _, _, s, _, _ in found if s})
    later = {}
    for i in range(0, len(sessions), 200):
        chunk = sessions[i : i + 200]
        marks = ",".join("?" * len(chunk))
        for row in conn.execute(
            f"SELECT id, called_at, session_id, tool_name, input_json FROM tool_calls "
            f"WHERE session_id IN ({marks}) AND tool_name IN ('run_command', 'edit_file', "
            f"'create_file', 'edit_code') ORDER BY id",
            chunk,
        ):
            later.setdefault(row[2], []).append(row)
    out = {k: {"delivered": 0, "followed": 0} for k in COUNTS}
    newest = None
    for kind, doc, session, row_id, at in found:
        out[kind]["delivered"] += 1
        newest = at if newest is None or at > newest else newest
        end = at + dt.timedelta(days=window_days)
        for later_id, later_at, _, tool, raw in later.get(session, []):
            if later_id <= row_id or _parse_time(later_at) > end:
                continue
            if _action(tool, raw, doc) in COUNTS[kind]:
                out[kind]["followed"] += 1
                break
    out["newest_delivery"] = newest.isoformat(sep=" ") if newest else None
    return out


def share_anchored(root, binary):
    """`{"specs": {"live": n, "anchored": n}, "plans": {...}}`, or None when the binary cannot run.

    A document with no `status:` is live, so the many plans with no frontmatter sit in the
    denominator of `plans`: read the two shares apart.
    """
    files = subprocess.run(
        ["git", "-C", str(root), "ls-files", "-z", "--", *DOC_ROOTS],
        capture_output=True,
        text=True,
    ).stdout.split("\0")
    out = {"specs": {"live": 0, "anchored": 0}, "plans": {"live": 0, "anchored": 0}}
    for rel in sorted(f for f in files if f.endswith(".md")):
        if any(part.startswith(".") for part in rel.split("/")):
            continue
        try:
            run = subprocess.run(
                [binary, "anchors", rel, "--json", "--project", str(root)],
                capture_output=True,
                text=True,
                timeout=60,
            )
            data = json.loads(run.stdout)
        except (OSError, ValueError, subprocess.TimeoutExpired):
            return None
        if not data.get("live", False):
            continue
        kind = "specs" if rel.startswith("docs/superpowers/specs/") else "plans"
        out[kind]["live"] += 1
        out[kind]["anchored"] += bool(data.get("anchors"))
    return out


def _git(root, *args):
    return subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True)


def warned_commits(root, binary, since, window_days):
    """`{"commits": n, "warned": n, "amended": n}`, or None when the binary cannot run.

    Replays `codescout anchor-gate --commit <sha>` over every non-merge commit of the current
    branch committed on or after `since`. A commit is warned when the gate names at least one
    warning; it is amended when a commit of the same branch, that one included, touches a warned
    document within `window_days` of it.
    """
    log = _git(
        root, "log", "--no-merges", "--format=%H%x09%cI",
        f"--since={since.strftime('%Y-%m-%dT%H:%M:%S')}",
    ).stdout.splitlines()
    out = {"commits": 0, "warned": 0, "amended": 0}
    for line in log:
        sha, _, date = line.partition("\t")
        out["commits"] += 1
        try:
            run = subprocess.run(
                [binary, "anchor-gate", "--commit", sha, "--json", "--project", str(root)],
                capture_output=True, text=True, timeout=60,
            )
            warnings = json.loads(run.stdout).get("warnings", [])
        except (OSError, ValueError, subprocess.TimeoutExpired):
            return None
        if not warnings:
            continue
        out["warned"] += 1
        start = _parse_time(date)
        end = start + dt.timedelta(days=window_days)
        for doc in sorted({w["doc"] for w in warnings}):
            touched = _git(
                root, "log", "--format=%cI", f"--since={start.isoformat()}",
                f"--until={end.isoformat()}", "--", doc,
            ).stdout.split()
            if touched:
                out["amended"] += 1
                break
    return out



def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--since", type=float, default=30, help="days back (default 30)")
    p.add_argument("--window", type=float, default=7, help="days a delivery has to be followed")
    p.add_argument("--now", help="the clock, `YYYY-MM-DD HH:MM:SS` UTC (default: now)")
    p.add_argument("--db", help="usage.db (default: <root>/.codescout/usage.db)")
    p.add_argument("--bin", default="codescout", help="the codescout binary (default: PATH)")
    p.add_argument("--no-share", action="store_true", help="skip the share of anchored specs")
    p.add_argument("--no-gate", action="store_true", help="skip the replay of the gate over commits")
    p.add_argument("--json", action="store_true")
    args = p.parse_args(argv)
    root = _repo_root()
    now = _parse_time(args.now) if args.now else dt.datetime.now(dt.timezone.utc).replace(tzinfo=None)
    db = Path(args.db) if args.db else root / ".codescout" / "usage.db"
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    report = follow_up_report(conn, now - dt.timedelta(days=args.since), args.window)
    report["since_days"], report["window_days"], report["now"] = args.since, args.window, str(now)
    report["share"] = None if args.no_share else share_anchored(root, args.bin)
    since = now - dt.timedelta(days=args.since)
    report["gate"] = (
        None if args.no_gate else warned_commits(root, args.bin, since, args.window)
    )
    if args.json:
        print(json.dumps(report))
        return 0
    print(f"anchored specs, last {args.since:g} days up to {now}, follow-up window {args.window:g} days")
    for kind, what in (("push", "S3 push (a spec rests on the file)"),
                       ("stale", "S5 stale (anchors changed)"),
                       ("teach", "S6 teach (no anchors)")):
        c = report[kind]
        print(f"  {what}: {c['delivered']} delivered, {c['followed']} followed (a floor)")
    print(f"  newest delivery: {report['newest_delivery']}")
    share = report["share"]
    if share is None:
        print("  share of live specs and plans with anchors: not measured")
    else:
        for kind in ("specs", "plans"):
            c = share[kind]
            print(f"  live {kind} with anchors: {c['anchored']} of {c['live']}")
    print("  not measured: claim-decay entries (codescout box quality/claim-decay list)")
    gate = report["gate"]
    if gate is None:
        print("  anchor-gate replay: not measured")
    else:
        print(
            f"  anchor-gate replay: {gate['warned']} of {gate['commits']} commits warned, "
            f"{gate['amended']} of them amended their document within the window"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
