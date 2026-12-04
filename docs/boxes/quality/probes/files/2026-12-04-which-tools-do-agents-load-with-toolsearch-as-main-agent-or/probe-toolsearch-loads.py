#!/usr/bin/env python3
"""Which tools do agents load with ToolSearch, as main agent or subagent, per day?

A deferred tool costs one extra turn: the agent calls ToolSearch `select:<tool>` before the first use. A tool that
agents load by themselves, again and again, is a candidate for the one preload line of the SessionStart and
SubagentStart hooks (codescout-companion hooks/session-start.mjs, hooks/subagent-guidance.mjs).

`.codescout/usage.db` cannot answer this: it records codescout calls only. This probe reads the Claude Code session
transcripts (`<profile>/projects/-home-marius-work-claude-codescout*/**/*.jsonl`).

WHAT IT COUNTS
  * "load" = one distinct `tool_use` id of ToolSearch, per tool named after `select:`. A resumed session copies its
    history into a new file: ids are de-duplicated, never records.
  * "sub" = the file lies under `/subagents/`; every other file is "main".
  * the day = the record's own `timestamp` (UTC date). A file edited after --since may hold older records: they are
    dropped by their own timestamp.
  * keyword queries (no `select:`) are counted apart, per caller.

BLIND SPOTS
  * Only transcripts still on this machine, in the profiles given. Every count is a floor.
  * A name that no longer exists (a renamed tool) is counted like any other: read the names. On 2026-11-27/28 the
    installed SubagentStart hook still named `semantic_search`, so 1,083 injected copies sent agents to a dead name; the
    hook was fixed in 1.23.15 (2026-11-29). Compare days across a plugin version change with care.
  * Whether the agent used the tool after it loaded it is not measured.

Usage: codescout py <this file> [--since YYYY-MM-DD] [--profiles DIR ...] [--prefix mcp__codescout__] [--top N]
"""
from __future__ import annotations

import argparse
import collections
import datetime
import glob
import json
import os

PROFILES = [".claude", ".claude-kat", ".claude-sdd", ".claude-stef", ".claude-albert"]


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--since", default=(datetime.date.today() - datetime.timedelta(days=7)).isoformat())
    ap.add_argument("--profiles", nargs="*", default=[os.path.expanduser(f"~/{p}") for p in PROFILES])
    ap.add_argument("--prefix", default="mcp__codescout__", help="only tools with this prefix are listed")
    ap.add_argument("--top", type=int, default=30)
    a = ap.parse_args()
    since = datetime.date.fromisoformat(a.since)
    floor = datetime.datetime.combine(since, datetime.time()).timestamp()

    files = [
        f
        for p in a.profiles
        for f in glob.glob(f"{p}/projects/-home-marius-work-claude-codescout*/**/*.jsonl", recursive=True)
        if os.path.getmtime(f) >= floor
    ]
    seen: set[str] = set()
    loads: collections.Counter = collections.Counter()  # (who, tool)
    days: collections.Counter = collections.Counter()  # (day, who)
    keyword: collections.Counter = collections.Counter()
    per_file: collections.Counter = collections.Counter()  # (who, file) -> distinct ToolSearch calls
    for f in files:
        who = "sub" if "/subagents/" in f else "main"
        with open(f, errors="ignore") as fh:
            for line in fh:
                if '"ToolSearch"' not in line:
                    continue
                try:
                    d = json.loads(line)
                except ValueError:
                    continue
                day = (d.get("timestamp") or "")[:10]
                if not day or day < since.isoformat():
                    continue
                content = d.get("message", {}).get("content")
                if not isinstance(content, list):
                    continue
                for b in content:
                    if b.get("type") != "tool_use" or b.get("name") != "ToolSearch" or b["id"] in seen:
                        continue
                    seen.add(b["id"])
                    days[(day, who)] += 1
                    per_file[(who, f)] += 1
                    q = b["input"].get("query", "")
                    if not q.startswith("select:"):
                        keyword[who] += 1
                        continue
                    for t in q[len("select:"):].split(","):
                        if t.startswith(a.prefix):
                            loads[(who, t[len(a.prefix):])] += 1

    print(f"since {since} | {len(files)} transcript files | {len(seen)} distinct ToolSearch calls | keyword queries {dict(keyword)}")
    print("\nloads per tool (who tool count):")
    for (who, tool), n in loads.most_common(a.top):
        print(f"  {who:5} {tool:24} {n}")
    for who in ("main", "sub"):
        counts = [n for (w, _), n in per_file.items() if w == who]
        if counts:
            print(f"\n{who}: {len(counts)} transcripts with a ToolSearch call; {sum(n >= 2 for n in counts)} with 2 or more "
                  f"(the extra round trips after the preload); {sum(counts) / len(counts):.2f} calls per transcript")
    print("\nToolSearch calls per day (day main sub):")
    for day in sorted({d for d, _ in days}):
        print(f"  {day} {days[(day, 'main')]:5} {days[(day, 'sub')]:5}")


if __name__ == "__main__":
    main()
