"""For each identical-first-old_string batch pair, compare the edit that actually FAILED.

The error names the failing index: `edit[k]: old_string not found ...` or `edits[k]: ...`. Compare
that edit's old_string with the retry's edits. Read-only.

Usage: python3 -I cause46_failing_edit.py <usage.db> <pairs.tsv>
"""
import json
import re
import sqlite3
import sys
from collections import Counter

db, pairs = sys.argv[1], sys.argv[2]
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)


def edits_of(raw):
    j = json.loads(raw)
    e = j.get("edits")
    if isinstance(e, str):
        try:
            e = json.loads(e)
        except Exception:
            return []
    return [x.get("old_string") for x in e if isinstance(x, dict)] if isinstance(e, list) else []


def collapse(s):
    return re.sub(r"\s+", " ", s).strip()


C = Counter()
rows = []
for line in open(pairs):
    f = line.rstrip("\n").split("\t")
    fid, rid, err = int(f[0]), int(f[1]), f[9]
    m = re.match(r"edits?\[(\d+)\]", err)
    fraw = con.execute("SELECT input_json FROM tool_calls WHERE id=?", (fid,)).fetchone()[0]
    rraw = con.execute("SELECT input_json FROM tool_calls WHERE id=?", (rid,)).fetchone()[0]
    fe, re_ = edits_of(fraw), edits_of(rraw)
    if not m:
        C["error names no index"] += 1
        rows.append((fid, "no index", len(fe), len(re_)))
        continue
    k = int(m.group(1))
    C["failing index 0 (the first edit)" if k == 0 else "failing index > 0 (a later edit)"] += 1
    if k >= len(fe):
        C["index out of range"] += 1
        continue
    bad = fe[k]
    if bad in re_:
        verdict = "failing old_string resent unchanged"
    elif any(collapse(bad) == collapse(x or "") for x in re_):
        verdict = "failing old_string resent, whitespace changed only"
    else:
        verdict = "failing old_string changed"
    C["  -> " + verdict] += 1
    rows.append((fid, k, verdict, len(fe), len(re_)))

for k, v in sorted(C.items()):
    print(f"{v:3d}  {k}")
print()
for r in rows:
    print(r)
