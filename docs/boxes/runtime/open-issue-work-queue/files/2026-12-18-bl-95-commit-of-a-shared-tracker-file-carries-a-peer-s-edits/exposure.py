#!/usr/bin/env python3
"""Exposure proxy for BL-95: same-file commits by two different sessions within WINDOW minutes, per ISO week and path class.

A capture needs two sessions writing one file at the same time; a pair of commits of one file by two sessions close in time
is the visible trace of that overlap. Counts only commits that carry a Session-Id trailer. Usage: exposure.py <repo> <since>"""
import collections, subprocess, sys, datetime

WINDOW = 60 * 60
repo, since = sys.argv[1], sys.argv[2]
SEP = "\x1e"
out = subprocess.run(["git", "-C", repo, "log", "--no-merges", f"--since={since}",
                      f"--format={SEP}%H %ct %(trailers:key=Session-Id,valueonly,separator=%x2C)", "--name-only"],
                     capture_output=True, text=True, check=True).stdout

def cls(p: str) -> str:
    if p.startswith("docs/trackers/"): return "flat-tracker"
    if p.startswith("docs/boxes/") and p.endswith("/readme.md"): return "box-readme"
    if p.startswith("docs/boxes/"): return "box-entry"
    if p.startswith("docs/"): return "other-doc"
    return "code"

by_file = collections.defaultdict(list)
commits = collections.Counter()
signed = collections.Counter()
for block in out.split(SEP)[1:]:
    lines = [l for l in block.splitlines() if l.strip()]
    if not lines: continue
    parts = lines[0].split(" ", 2)
    ts, sess = int(parts[1]), (parts[2].strip() if len(parts) > 2 else "")
    week = datetime.date.fromtimestamp(ts).isocalendar()
    wk = f"{week[0]}-W{week[1]:02d}"
    commits[wk] += 1
    if not sess: continue
    signed[wk] += 1
    for p in lines[1:]:
        by_file[p].append((ts, sess.split(",")[0]))

pairs = collections.defaultdict(collections.Counter)
for p, evs in by_file.items():
    evs.sort()
    for (t1, s1), (t2, s2) in zip(evs, evs[1:]):
        if s1 != s2 and t2 - t1 <= WINDOW:
            wk = datetime.date.fromtimestamp(t2).isocalendar()
            pairs[f"{wk[0]}-W{wk[1]:02d}"][cls(p)] += 1
            if len(sys.argv) > 3 and cls(p) == sys.argv[3]:
                print(f"pair {datetime.datetime.fromtimestamp(t2):%m-%d %H:%M} {(t2 - t1) // 60:>3} min {s1[:8]} {s2[:8]} {p}")

classes = ["flat-tracker", "box-entry", "box-readme", "other-doc", "code"]
print("week      commits signed  " + "  ".join(f"{c:>12}" for c in classes))
for wk in sorted(commits):
    print(f"{wk}  {commits[wk]:>7} {signed[wk]:>6}  " + "  ".join(f"{pairs[wk][c]:>12}" for c in classes))
