"""How does an agent recover from edit_stale_match? Compare the failing old_string
with the next successful edit_file old_string on the same file in the same session.

Read-only. Usage: python3 -I stale_retry.py <usage.db> <project-root>
"""
import difflib
import json
import re
import sqlite3
import sys
from collections import Counter
from datetime import datetime

db, ROOT = sys.argv[1], sys.argv[2].rstrip("/")
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
WINDOW = 600  # seconds in which a retry counts

Q = """
SELECT called_at, session_id, tool_name, outcome, err_family,
       json_extract(input_json,'$.path'), json_extract(input_json,'$.workspace'), input_json
FROM tool_calls
WHERE tool_name IN ('edit_file','edit_code','read_file') AND session_id IS NOT NULL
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


def olds(raw):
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


def ws_collapse(s):
    return re.sub(r"\s+", " ", s).strip()


rows = []
for (at, sid, tool, outcome, fam, p, ws, raw) in con.execute(Q):
    rows.append((ts(at), sid, tool, outcome, fam, absf(p, ws), raw))

by_sid = {}
for i, r in enumerate(rows):
    by_sid.setdefault(r[1], []).append(r)

res = Counter()
kinds = Counter()
ratios = []
for sid, rs in by_sid.items():
    for i, (t, _, tool, outcome, fam, f, raw) in enumerate(rs):
        if not (tool == "edit_file" and fam == "edit_stale_match"):
            continue
        res["stale rows"] += 1
        fo = olds(raw)
        nxt = None
        reread = False
        for (t2, _, tool2, out2, fam2, f2, raw2) in rs[i + 1:]:
            if t2 - t > WINDOW:
                break
            if f2 != f:
                continue
            if tool2 == "read_file" and out2 == "success":
                reread = True
            if tool2 in ("edit_file", "edit_code") and out2 == "success":
                nxt = (tool2, raw2)
                break
        if nxt is None:
            res["no successful edit of the file within 10 min"] += 1
            continue
        res["recovered within 10 min"] += 1
        res["  of which a read_file came first" if reread else "  of which no read_file came first"] += 1
        if nxt[0] != "edit_file":
            kinds["next success was edit_code"] += 1
            continue
        so = olds(nxt[1])
        if not fo or not so:
            kinds["no old_string to compare"] += 1
            continue
        a, b = fo[0], so[0]
        r = difflib.SequenceMatcher(None, a, b).ratio()
        ratios.append(r)
        if a == b:
            kinds["identical old_string succeeded (file changed or transient)"] += 1
        elif ws_collapse(a) == ws_collapse(b):
            kinds["differs by whitespace only"] += 1
        elif b in a:
            kinds["retry old_string is a shorter piece of the failing one"] += 1
        elif a in b:
            kinds["retry old_string is longer (failing one was a piece of it)"] += 1
        elif r >= 0.6:
            kinds["similar (ratio >= 0.6), other differences"] += 1
        else:
            kinds["different text (ratio < 0.6): another edit"] += 1

for k, v in res.items():
    print(f"{v:4d}  {k}")
print()
for k, v in kinds.most_common():
    print(f"{v:4d}  {k}")
