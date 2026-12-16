"""Join each edit_stale_match failure to the earlier calls on the same file.

Read-only. Usage: python3 -I stale_join.py <usage.db> <project-root>
"""
import json
import sqlite3
import sys
import bisect
import statistics
from collections import Counter, defaultdict
from datetime import datetime

db, ROOT = sys.argv[1], sys.argv[2].rstrip("/")
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)

Q = """
SELECT id, called_at, session_id, tool_name, outcome, err_family,
       json_extract(input_json,'$.path'), json_extract(input_json,'$.workspace'),
       CASE WHEN tool_name='edit_file' AND err_family='edit_stale_match' THEN input_json END
FROM tool_calls
WHERE tool_name IN ('read_file','symbols','edit_file','edit_code','create_file','run_command')
  AND session_id IS NOT NULL
ORDER BY called_at, id
"""


def ts(s):
    return datetime.fromisoformat(s).timestamp()


def olds(raw):
    """All old_string values of one edit_file call (top level or edits[])."""
    try:
        j = json.loads(raw)
    except Exception:
        return []
    out = []
    if isinstance(j.get("old_string"), str):
        out.append(j["old_string"])
    e = j.get("edits")
    if isinstance(e, str):
        try:
            e = json.loads(e)
        except Exception:
            e = None
    if isinstance(e, list):
        out += [x["old_string"] for x in e if isinstance(x, dict) and isinstance(x.get("old_string"), str)]
    return out


def absf(p, ws):
    if not p:
        return None
    if p.startswith("/"):
        return p
    base = (ws or ROOT).rstrip("/")
    return base + "/" + p.lstrip("./") if p.startswith("./") else base + "/" + p


reads = defaultdict(list)    # abs -> [(t, session)]
writes = defaultdict(list)   # abs -> [(t, session)]
runs = defaultdict(list)     # session -> [t]
fails = []
for (rid, at, sid, tool, outcome, fam, p, ws, old) in con.execute(Q):
    t = ts(at)
    f = absf(p, ws)
    ok = outcome == "success"
    if tool == "run_command":
        runs[sid].append(t)
    elif tool in ("read_file", "symbols") and ok and f:
        reads[f].append((t, sid))
    elif tool in ("edit_file", "edit_code", "create_file") and ok and f:
        writes[f].append((t, sid))
    if tool == "edit_file" and fam == "edit_stale_match":
        fails.append((rid, at, t, sid, f, olds(old)))

cls = Counter()
by_week = defaultdict(Counter)
gaps = defaultdict(list)
run_between = Counter()
shape = defaultdict(Counter)
samples = defaultdict(list)

for (rid, at, t, sid, f, old) in fails:
    own_reads = [x for x, s in reads.get(f, []) if s == sid and x < t]
    own_writes = [x for x, s in writes.get(f, []) if s == sid and x < t]
    last_read = max(own_reads) if own_reads else None
    if last_read is None and not own_writes:
        c = "never_read_never_written"
    elif last_read is None:
        c = "own_write_no_read"
    elif any(x > last_read for x in own_writes):
        c = "own_write_after_read"
    elif any(x > last_read and s != sid for x, s in writes.get(f, []) if x < t):
        c = "other_session_wrote_after_read"
    else:
        c = "read_nothing_detected"
    cls[c] += 1
    wk = datetime.fromisoformat(at).strftime("%G-W%V")
    by_week[wk][c] += 1
    if last_read is not None:
        gaps[c].append(t - last_read)
        rs = runs.get(sid, [])
        n = bisect.bisect_left(rs, t) - bisect.bisect_right(rs, last_read)
        if c == "read_nothing_detected":
            run_between["run_command between read and edit" if n else "no run_command between"] += 1
    feats = []
    if not old or all(not x for x in old):
        feats.append("no_old_string_found")
    if any("\n" in x for x in old):
        feats.append("real_newline")
    if any("\\n" in x for x in old):
        feats.append("literal_backslash_n")
    if any('\\"' in x for x in old):
        feats.append("literal_backslash_quote")
    if any(x != x.strip() for x in old if x):
        feats.append("edge_whitespace")
    if "/.worktrees/" in (f or ""):
        feats.append("in_worktree")
    for ft in feats:
        shape[c][ft] += 1
    shape[c]["_rows"] += 1
    o = (old[0] if old else "")
    if len(samples[c]) < 3:
        samples[c].append((at[:19], (f or "").replace(ROOT, "."), o[:70].replace("\n", "<NL>")))

total = len(fails)
print(f"edit_stale_match rows on edit_file: {total}")
for c, n in cls.most_common():
    g = gaps.get(c)
    gtxt = f"  median {statistics.median(g):.0f}s since last read, p90 {sorted(g)[int(len(g)*0.9)]:.0f}s" if g else ""
    sh = shape[c]
    print(f"{c:34s} {n:4d} {100*n/total:5.1f}%{gtxt}")
    print("   features:", {k: v for k, v in sorted(sh.items()) if k != "_rows"})
print("\nread_nothing_detected, run_command between read and edit:", dict(run_between))
print("\nby week (ISO):")
for wk in sorted(by_week):
    print(wk, dict(by_week[wk]))
print("\nsamples (time, file, old_string head):")
for c, rows in samples.items():
    print(f"[{c}]")
    for r in rows:
        print("  ", r)
