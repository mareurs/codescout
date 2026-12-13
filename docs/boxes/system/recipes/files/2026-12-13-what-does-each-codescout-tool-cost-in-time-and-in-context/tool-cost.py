#!/usr/bin/env python3
"""What does each codescout tool cost in time and in context, per tool and per mode?

    python3 tool-cost.py [--db .codescout/usage.db] [--client claude-code] [--days 30] [--min-rows 30]

Reads `tool_calls` of usage.db read-only. The window is the N days before the NEWEST row, not before
the clock, so the clock never enters the selector. Prints one table per tool, then one per mode of
`symbols` (name search or overview; on a file, a directory, a glob or no path; with or without body),
`get_guide` (topic), `workspace` (action),
`librarian` (action) and `references` (first call of a Claude Code session or a later one).

Blind spots: `latency_ms` excludes the write-lock wait, the recorder work and MCP transport;
`output_bytes` is the text the caller received, so a buffered result counts as its envelope;
`run_command` time is the command's own; usage.db keeps 30 days, so a longer window is a floor;
the first `references` call of a session is a proxy for a cold language server, not its state.
"""
import argparse
import json
import os
import sqlite3
import sys


def q(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(p * len(xs)))] if xs else None


def table(title, groups, min_rows):
    print(f"\n{title}")
    kept = [(name, rows) for name, rows in sorted(groups.items(), key=lambda kv: -len(kv[1])) if len(rows) >= min_rows]
    if not kept:
        print(f"no group has {min_rows} rows or more ({sum(len(r) for r in groups.values())} rows in {len(groups)} groups)")
        return
    print(f"{'group':44} {'n':>6} {'p50ms':>7} {'p90ms':>7} {'p99ms':>7} {'>=10s%':>6} {'outB50':>7} {'outB90':>7} {'buf%':>5}")
    for name, rows in kept:
        lat = [r[0] or 0 for r in rows]
        out = [r[1] for r in rows if r[1] is not None]
        buf = 100 * sum(r[2] or 0 for r in rows) / len(rows)
        print(f"{name[:44]:44} {len(rows):6} {q(lat, .5):7} {q(lat, .9):7} {q(lat, .99):7} "
              f"{100 * sum(x >= 10000 for x in lat) / len(lat):6.1f} {str(q(out, .5)):>7} {str(q(out, .9)):>7} {buf:5.1f}")


def args_of(text):
    try:
        value = json.loads(text or "{}")
    except ValueError:
        return {}
    return value if isinstance(value, dict) else {}


def mode(tool, a):
    if tool == "symbols":
        body = a.get("include_body") in (True, "true") or a.get("detail_level") == "full"
        p = a.get("path") or ""
        where = ("no path" if not p else "glob" if any(ch in p for ch in "*?[")
                 else "file" if os.path.splitext(p.rstrip("/"))[1] else "directory")
        return ("name search" if a.get("name") else "overview") + f", {where}" + (", body" if body else ", no body")
    if tool == "get_guide":
        return str(a.get("topic"))
    if tool == "workspace":
        return "post_compact" if a.get("post_compact") else str(a.get("action"))
    if tool == "librarian":
        return str(a.get("action"))
    return None


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--db", default=".codescout/usage.db")
    p.add_argument("--client", default="claude-code")
    p.add_argument("--days", type=int, default=30)
    p.add_argument("--min-rows", type=int, default=30)
    o = p.parse_args(argv)
    c = sqlite3.connect(f"file:{o.db}?mode=ro", uri=True)
    newest = c.execute("SELECT MAX(called_at) FROM tool_calls").fetchone()[0]
    if newest is None:
        print("usage.db holds no tool_calls row")
        return 1
    low = c.execute("SELECT strftime('%Y-%m-%d %H:%M:%f', ?, ?)", (newest, f"-{o.days} days")).fetchone()[0]
    rows = c.execute(
        "SELECT tool_name, input_json, latency_ms, output_bytes, overflowed, cc_session_id FROM tool_calls "
        "WHERE client_name = ? AND called_at > ? AND called_at <= ? ORDER BY called_at",
        (o.client, low, newest)).fetchall()
    print(f"window {low} .. {newest}, client {o.client}: {len(rows)} rows")
    by_tool, by_mode, seen = {}, {}, set()
    for tool, inp, lat, out, buf, session in rows:
        by_tool.setdefault(tool, []).append((lat, out, buf))
        if tool == "references":
            m = "first call of the session" if session not in seen else "later call"
            seen.add(session)
        else:
            m = mode(tool, args_of(inp))
        if m is not None:
            by_mode.setdefault(tool, {}).setdefault(m, []).append((lat, out, buf))
    table("per tool", by_tool, o.min_rows)
    for tool in ("symbols", "librarian", "get_guide", "workspace", "references"):
        if tool in by_mode:
            table(f"{tool} per mode", by_mode[tool], max(5, o.min_rows // 6))
    return 0


if __name__ == "__main__":
    sys.exit(main())
