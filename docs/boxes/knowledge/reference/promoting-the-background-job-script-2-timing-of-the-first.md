---
kind: entry
status: in-force
title: 'Promoting the background-job: Script 2: timing of the first read before the wake, and starts with no wake (mine_wake3.py)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

Output for the baseline: "early reads (before wake): 87", the calls-between histogram and the seconds line. Main sessions only.

```python
#!/usr/bin/env python3
"""Detail: early reads before the wake, and main-session starts with no wake."""
import json, os, re, time, glob, collections

HOME = os.path.expanduser("~")
cut = time.time() - 7 * 86400
PROFILES = [".claude", ".claude-sdd", ".claude-kat", ".claude-stef"]
OUTID = re.compile(r'(@bg_[0-9a-f]{8})')
BGID = re.compile(r"@bg_[0-9a-f]+")
WAKE = re.compile(r"codescout background job (@bg_[0-9a-f]+) (ended|is still running)")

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

def secs(a, b):
    from datetime import datetime
    f = lambda s: datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp()
    return f(b) - f(a)

gap_calls = collections.Counter()
gap_secs = []
reasons = collections.Counter()
samples = []
nowake_samples = []
for prof in PROFILES:
    d = f"{HOME}/{prof}/projects/-home-marius-work-claude-codescout"
    for f in glob.glob(d + "/**/*.jsonl", recursive=True):
        if os.path.getmtime(f) < cut or "/subagents/" in f:
            continue
        seq = []  # ordered events
        starts = {}
        any_wake_in_file = False
        for line in open(f, errors="replace"):
            try:
                r = json.loads(line)
            except Exception:
                continue
            ts = r.get("timestamp"); m = r.get("message") or {}
            if r.get("type") == "assistant":
                for b in m.get("content") or []:
                    if isinstance(b, dict) and b.get("type") == "tool_use":
                        inp = b.get("input") or {}
                        cmd = inp.get("command", "") if isinstance(inp, dict) else ""
                        if b["name"] == "mcp__codescout__run_command" and inp.get("run_in_background") in (True, "true"):
                            starts[b["id"]] = (ts, cmd)
                        else:
                            seq.append(("call", b["name"], cmd, ts))
            elif r.get("type") == "user":
                for b in (m.get("content") if isinstance(m.get("content"), list) else []):
                    if isinstance(b, dict) and b.get("type") == "tool_result" and b.get("tool_use_id") in starts:
                        mm = OUTID.search(text_of([b]))
                        if mm:
                            seq.append(("start", mm.group(1), starts[b["tool_use_id"]][1], starts[b["tool_use_id"]][0]))
                s = text_of(m.get("content"))
                if "Stop hook feedback" in s:
                    for w in WAKE.finditer(s):
                        seq.append(("wake", w.group(1), "", ts)); any_wake_in_file = True
        live = {}
        for i, e in enumerate(seq):
            if e[0] == "start":
                live[e[1]] = {"i": i, "ts": e[3], "cmd": e[2], "woke": False, "first_read": None, "n": 0}
            elif e[0] == "wake" and e[1] in live:
                live[e[1]]["woke"] = True
            elif e[0] == "call":
                ids = BGID.findall(e[2])
                for h in ids:
                    j = live.get(h)
                    if j and not j["woke"] and j["first_read"] is None:
                        j["first_read"] = (i - j["i"], secs(j["ts"], e[3]), e[2])
        for h, j in live.items():
            if j["first_read"]:
                gap_calls[min(j["first_read"][0], 6)] += 1
                gap_secs.append(j["first_read"][1])
                if len(samples) < 8:
                    samples.append((j["cmd"][:70], j["first_read"][1], j["first_read"][2][:60]))
            if not j["woke"]:
                reasons["file_has_other_wakes" if any_wake_in_file else "file_never_woken"] += 1
                if len(nowake_samples) < 6:
                    nowake_samples.append((prof, j["cmd"][:80], bool(j["first_read"])))

gap_secs.sort()
n = len(gap_secs)
print("early reads (before wake):", n)
print("calls between start and first read (6 = 6+):", sorted(gap_calls.items()))
if n:
    print("seconds to first read: min %.0f  median %.0f  p90 %.0f  max %.0f" % (gap_secs[0], gap_secs[n//2], gap_secs[int(n*.9)], gap_secs[-1]))
print("\nno-wake main starts:", dict(reasons))
print("\nearly-read samples (start cmd | secs | read cmd):")
for s in samples: print("  ", s)
print("\nno-wake samples (profile | cmd | read anyway):")
for s in nowake_samples: print("  ", s)
```

Script 2 (`mine_wake3.py`) is byte-identical to the file that produced the baseline. Script 1 (`mine_wake2.py`) differs from it by one deleted line, `lat = []`, which the original defined and never used, so the output does not change. Both were checked by diff and both compile. They were run from the session scratchpad with `python3 -I`. The only edit needed for a repeat is the `cut` line.

**Part of:** [[promoting-the-background-job-wake-hook-and-how-to-measure-it]]
