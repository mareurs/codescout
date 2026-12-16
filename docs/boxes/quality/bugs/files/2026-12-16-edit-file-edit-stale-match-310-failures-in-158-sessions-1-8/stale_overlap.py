"""For the own_write_after_read rows of the stale-match join: does the failing
old_string quote text that the session's own earlier write removed?

Read-only. Usage: python3 -I stale_overlap.py <usage.db> <project-root>
"""
import json
import sqlite3
import sys
from collections import Counter
from datetime import datetime

db, ROOT = sys.argv[1], sys.argv[2].rstrip("/")
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
MIN = 8  # shortest line (stripped) that counts as evidence

Q = """
SELECT id, called_at, session_id, tool_name, outcome, err_family,
       json_extract(input_json,'$.path'), json_extract(input_json,'$.workspace'), input_json
FROM tool_calls
WHERE tool_name IN ('read_file','symbols','edit_file','edit_code','create_file')
  AND session_id IS NOT NULL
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


def pairs(raw):
    """(old, new) pairs of one edit_file call."""
    try:
        j = json.loads(raw)
    except Exception:
        return []
    out = []
    if isinstance(j.get("old_string"), str):
        out.append((j["old_string"], j.get("new_string") or ""))
    e = j.get("edits")
    if isinstance(e, str):
        try:
            e = json.loads(e)
        except Exception:
            e = None
    if isinstance(e, list):
        out += [(x["old_string"], x.get("new_string") or "") for x in e
                if isinstance(x, dict) and isinstance(x.get("old_string"), str)]
    return out


def lines(s):
    return {x.strip() for x in s.splitlines() if len(x.strip()) >= MIN}


reads, writes, fails = {}, {}, []
for (rid, at, sid, tool, outcome, fam, p, ws, raw) in con.execute(Q):
    t, f = ts(at), absf(p, ws)
    if not f:
        continue
    ok = outcome == "success"
    if tool in ("read_file", "symbols") and ok:
        reads.setdefault((f, sid), []).append(t)
    elif tool in ("edit_file", "edit_code", "create_file") and ok:
        writes.setdefault((f, sid), []).append((t, tool, pairs(raw) if tool == "edit_file" else None))
    if tool == "edit_file" and fam == "edit_stale_match":
        fails.append((at, t, sid, f, [o for o, _ in pairs(raw)]))

res = Counter()
detail = []
for (at, t, sid, f, olds) in fails:
    rs = [x for x in reads.get((f, sid), []) if x < t]
    if not rs:
        continue
    lr = max(rs)
    ws_ = [w for w in writes.get((f, sid), []) if lr < w[0] < t]
    if not ws_:
        continue  # not an own_write_after_read row
    res["own_write_after_read"] += 1
    prior = {w[1] for w in ws_}
    if "edit_file" not in prior:
        res["prior writer is edit_code/create_file only: not testable here"] += 1
        continue
    removed, added = set(), set()
    for (_, tool, ps) in ws_:
        for (o, n) in (ps or []):
            ol, nl = lines(o), lines(n)
            removed |= ol - nl
            added |= nl - ol
    fl = set().union(*[lines(o) for o in olds]) if olds else set()
    if not fl:
        res["failing old_string has no line of >= %d chars" % MIN] += 1
    elif fl & removed:
        res["quotes text the earlier write removed (stale text)"] += 1
        detail.append((at[:19], f.replace(ROOT, "."), sorted(fl & removed)[0][:60]))
    elif fl & added:
        res["quotes text the earlier write added, none of the removed"] += 1
    else:
        res["no line shared with the earlier write"] += 1

for k, v in res.most_common():
    print(f"{v:4d}  {k}")
print("\nsamples of stale text (time, file, shared line):")
for d in detail[:6]:
    print("  ", d)
