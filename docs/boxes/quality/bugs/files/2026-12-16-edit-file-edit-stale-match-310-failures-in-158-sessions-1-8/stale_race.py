"""Is edit_stale_match a race with a write of the same file that finished just before?

For each edit_file call, the gap between its start and the end of the latest
successful write of the same file (any session, any agent). Failures against
the base rate of successful edit_file calls.

Read-only. Usage: python3 -I stale_race.py <usage.db> <project-root>
"""
import bisect
import sqlite3
import sys
from collections import Counter
from datetime import datetime

db, ROOT = sys.argv[1], sys.argv[2].rstrip("/")
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)

Q = """
SELECT id, called_at, started_at, tool_name, outcome, err_family, session_id, agent_id,
       json_extract(input_json,'$.path'), json_extract(input_json,'$.workspace')
FROM tool_calls
WHERE tool_name IN ('edit_file','edit_code','create_file') AND started_at IS NOT NULL
ORDER BY called_at, id
"""


def ts(s):
    return datetime.fromisoformat(s).timestamp()


def absf(p, ws):
    if not p:
        return None
    if p.startswith("/"):
        return p
    return (ws or ROOT).rstrip("/") + "/" + (p[2:] if p.startswith("./") else p)


writes = {}   # file -> [(end, start, id, session, agent)]  (successful writes, sorted by end)
calls = []    # edit_file calls: (start, end, id, file, outcome, fam, session, agent)
for (rid, end, start, tool, outcome, fam, sid, aid, p, ws) in con.execute(Q):
    f = absf(p, ws)
    if not f:
        continue
    e, s = ts(end), ts(start)
    if outcome == "success":
        writes.setdefault(f, []).append((e, s, rid, sid, aid))
    if tool == "edit_file":
        calls.append((s, e, rid, f, outcome, fam, sid, aid))

ends = {f: [w[0] for w in ws_] for f, ws_ in writes.items()}


def bucket(gap):
    if gap is None:
        return "no earlier write of the file"
    if gap < 0:
        return "1 overlaps the write (started before it ended)"
    if gap < 0.1:
        return "2 within 0.1 s"
    if gap < 2:
        return "3 0.1 to 2 s"
    if gap < 60:
        return "4 2 to 60 s"
    return "5 over 60 s"


def prev_gap(s, f, rid):
    es = ends.get(f)
    if not es:
        return None, None
    i = bisect.bisect_right(es, s + 0.0005)  # writes that ended by (about) the call start
    # include writes that overlap: those with start < s < end are found below
    cand = [w for w in writes[f] if w[2] != rid and w[1] <= s < w[0]]
    if cand:
        return s - cand[0][0], cand[0]
    j = i - 1
    while j >= 0 and writes[f][j][2] == rid:
        j -= 1
    if j < 0:
        return None, None
    w = writes[f][j]
    return s - w[0], w


fail, base = Counter(), Counter()
fail_same_actor = Counter()
for (s, e, rid, f, outcome, fam, sid, aid) in calls:
    gap, w = prev_gap(s, f, rid)
    b = bucket(gap)
    if fam == "edit_stale_match":
        fail[b] += 1
        if w:
            fail_same_actor["same session" if w[3] == sid else "other session"] += 1
    elif outcome == "success":
        base[b] += 1

nf, nb = sum(fail.values()), sum(base.values())
print(f"{'gap to the latest earlier write of the same file':52s} {'stale fails':>12s} {'ok edits':>12s}")
for b in sorted(set(fail) | set(base)):
    print(f"{b:52s} {fail[b]:5d} {100*fail[b]/nf:5.1f}% {base[b]:6d} {100*base[b]/nb:5.1f}%")
print(f"\n{nf} failures, {nb} successful edit_file calls")
print("writer of the nearest earlier write, failures:", dict(fail_same_actor))
