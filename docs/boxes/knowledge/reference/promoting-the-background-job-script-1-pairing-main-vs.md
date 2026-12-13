---
kind: entry
status: in-force
title: 'Promoting the background-job: Script 1: pairing, main vs subagent, reads before the wake (mine_wake2.py)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

Output for the baseline: the `main` and `subagent` lines. Its start-id regex only matches starts whose result carries `output_id`, which is why only 624 of 1,069 starts pair.

```python
#!/usr/bin/env python3
"""Pair each codescout bg start with its wake; detect polling; list tool names like monitor."""
import json, os, re, sys, time, glob, collections

HOME = os.path.expanduser("~")
cut = time.time() - 7 * 86400
PROFILES = [".claude", ".claude-sdd", ".claude-kat", ".claude-stef"]
OUTID = re.compile(r'"output_id"\s*:\s*"(@bg_[0-9a-f]+)"|output_id\\?"\s*:\s*\\?"(@bg_[0-9a-f]+)')
BGID = re.compile(r"@bg_[0-9a-f]+")
WAKE = re.compile(r"codescout background job (@bg_[0-9a-f]+) (ended|is still running)")
SLEEP = re.compile(r"(^|[;&|\s])sleep\s+\d|tail\s+--pid")

def text_of(content):
    if isinstance(content, str):
        return content
    out = []
    for b in content or []:
        if isinstance(b, dict):
            if b.get("type") == "text":
                out.append(b.get("text", ""))
            elif b.get("type") == "tool_result":
                c = b.get("content")
                out.append(c if isinstance(c, str) else text_of(c))
    return "\n".join(out)

names = collections.Counter()
res = collections.defaultdict(collections.Counter)

for prof in PROFILES:
    d = f"{HOME}/{prof}/projects/-home-marius-work-claude-codescout"
    for f in glob.glob(d + "/**/*.jsonl", recursive=True):
        if os.path.getmtime(f) < cut:
            continue
        sub = "/subagents/" in f
        who = "subagent" if sub else "main"
        events = []   # (kind, id, ts, extra)
        starts = {}   # tool_use_id -> ts
        for line in open(f, errors="replace"):
            try:
                r = json.loads(line)
            except Exception:
                continue
            ts = r.get("timestamp")
            m = r.get("message") or {}
            if r.get("type") == "assistant":
                for b in m.get("content") or []:
                    if not (isinstance(b, dict) and b.get("type") == "tool_use"):
                        continue
                    n = b.get("name", "")
                    names[n] += 1
                    inp = b.get("input") or {}
                    cmd = inp.get("command", "") if isinstance(inp, dict) else ""
                    if n == "mcp__codescout__run_command" and inp.get("run_in_background") in (True, "true"):
                        starts[b["id"]] = ts
                    else:
                        ids = BGID.findall(cmd) + BGID.findall(str(inp.get("path", "")))
                        if ids:
                            events.append(("read", ids[0], ts, ""))
                        if SLEEP.search(cmd):
                            events.append(("sleep", None, ts, ""))
                        if n in ("Monitor", "ScheduleWakeup"):
                            events.append((n, None, ts, ""))
            elif r.get("type") == "user":
                # tool_result for a start?
                for b in (m.get("content") if isinstance(m.get("content"), list) else []):
                    if isinstance(b, dict) and b.get("type") == "tool_result" and b.get("tool_use_id") in starts:
                        s = text_of([b])
                        mm = OUTID.search(s)
                        if mm:
                            events.append(("start", mm.group(1) or mm.group(2), starts[b["tool_use_id"]], ""))
                s = text_of(m.get("content"))
                if "Stop hook feedback" in s:
                    for w in WAKE.finditer(s):
                        events.append(("wake", w.group(1), ts, w.group(2)))
        # pair
        open_jobs = {}
        for kind, hid, ts, extra in events:
            if kind == "start":
                open_jobs[hid] = {"ts": ts, "woke": False, "polled": 0, "sleeps": 0}
            elif kind == "wake" and hid in open_jobs:
                j = open_jobs[hid]
                if not j["woke"]:
                    j["woke"] = True; j["wake_ts"] = ts
            elif kind == "read" and hid in open_jobs:
                j = open_jobs[hid]
                if not j["woke"]:
                    j["polled"] += 1
            elif kind in ("sleep", "Monitor", "ScheduleWakeup"):
                for j in open_jobs.values():
                    if not j["woke"]:
                        j["sleeps"] += 1
        for hid, j in open_jobs.items():
            c = res[who]
            c["bg_starts"] += 1
            c["woke"] += j["woke"]
            if not j["woke"]:
                c["no_wake"] += 1
            if j["polled"]:
                c["read_before_wake"] += 1
            if j["sleeps"]:
                c["sleep_monitor_wakeup_while_open"] += 1
            if j["woke"] and not j["polled"] and not j["sleeps"]:
                c["clean_wake_flow"] += 1

for who, c in res.items():
    print(who, dict(c))
print("\ntool names matching monitor/wakeup/cron/loop:")
for n, v in names.most_common():
    if re.search(r"monitor|wakeup|cron|loop", n, re.I):
        print(f"  {v:5d} {n}")
print("\ntop 12 tool names:")
for n, v in names.most_common(12):
    print(f"  {v:5d} {n}")
```

**Part of:** [[promoting-the-background-job-wake-hook-and-how-to-measure-it]]
