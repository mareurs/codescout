"""Two follow-ups on edit_stale_match retries.

A. The same old_string failed, then succeeded: what happened in between?
B. The retry differs by whitespace only: which whitespace?

Read-only. Usage: python3 -I stale_deep.py <usage.db> <project-root>
"""
import json
import re
import sqlite3
import statistics
import sys
from collections import Counter
from datetime import datetime

db, ROOT = sys.argv[1], sys.argv[2].rstrip("/")
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
WINDOW = 600

Q = """
SELECT called_at, session_id, tool_name, outcome, err_family,
       json_extract(input_json,'$.path'), json_extract(input_json,'$.workspace'), input_json
FROM tool_calls
WHERE session_id IS NOT NULL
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


def collapse(s):
    return re.sub(r"\s+", " ", s).strip()


def ws_kind(a, b):
    la, lb = a.split("\n"), b.split("\n")
    if "\r" in a or "\r" in b:
        return "CRLF"
    if len(la) != len(lb):
        return "different line count (blank lines or wrapping)"
    kinds = set()
    for x, y in zip(la, lb):
        if x == y:
            continue
        if x.rstrip() != y.rstrip():
            if x.strip() == y.strip():
                kinds.add("leading indentation")
            else:
                kinds.add("spacing inside a line")
        else:
            kinds.add("trailing whitespace")
        if ("\t" in x) != ("\t" in y):
            kinds.add("tab vs spaces")
    return " + ".join(sorted(kinds)) or "other"


allrows = []
for (at, sid, tool, outcome, fam, p, ws, raw) in con.execute(Q):
    allrows.append((ts(at), sid, tool, outcome, fam, absf(p, ws), raw))

by_sid = {}
for r in allrows:
    by_sid.setdefault(r[1], []).append(r)
writes_by_file = {}
for r in allrows:
    if r[2] in ("edit_file", "edit_code", "create_file") and r[3] == "success" and r[5]:
        writes_by_file.setdefault(r[5], []).append((r[0], r[1]))

A = Counter()
gaps = []
B = Counter()
Bext = Counter()
Bmode = Counter()
for sid, rs in by_sid.items():
    for i, (t, _, tool, outcome, fam, f, raw) in enumerate(rs):
        if not (tool == "edit_file" and fam == "edit_stale_match"):
            continue
        fo = olds(raw)
        nxt = None
        for j in range(i + 1, len(rs)):
            t2, _, tool2, out2, fam2, f2, raw2 = rs[j]
            if t2 - t > WINDOW:
                break
            if f2 == f and tool2 == "edit_file" and out2 == "success":
                nxt = j
                break
        if nxt is None or not fo:
            continue
        so = olds(rs[nxt][6])
        if not so:
            continue
        a, b = fo[0], so[0]
        t2 = rs[nxt][0]
        if a == b:
            gaps.append(t2 - t)
            jf, js = json.loads(raw), json.loads(rs[nxt][6])
            same_args = (jf.get("path"), jf.get("workspace")) == (js.get("path"), js.get("workspace"))
            A["  same path and workspace argument" if same_args else "  DIFFERENT path or workspace argument"] += 1
            if not same_args:
                A["    e.g. " + str((jf.get("path"), jf.get("workspace"), js.get("path"), js.get("workspace")))[:200]] += 1
            between = rs[i + 1:nxt]
            A["identical retry"] += 1
            tools = {x[2] for x in between}
            own_w = [x for x in between if x[2] in ("edit_file", "edit_code", "create_file") and x[3] == "success" and x[5] == f]
            other_w = [w for w in writes_by_file.get(f, []) if t < w[0] < t2 and w[1] != sid]
            A["  nothing in between (the next call)" if not between else "  something in between"] += 1
            if own_w:
                A["  own write of the same file in between"] += 1
            if other_w:
                A["  write of the same file by another session in between"] += 1
            if "run_command" in tools:
                A["  run_command in between"] += 1
            if between and not own_w and not other_w and "run_command" not in tools:
                A["  only reads/greps/other files in between: no detected change"] += 1
            if t2 - t < 2:
                A["  retry within 2 s (a retried call, not a new decision)"] += 1
        elif collapse(a) == collapse(b):
            B[ws_kind(a, b)] += 1
            Bext[(ws_kind(a, b) == 'leading indentation', f.rsplit('.', 1)[-1] if '.' in f.rsplit('/', 1)[-1] else '(none)')] += 1
            Bmode[(ws_kind(a, b), 'batch edits[]' if 'edits' in json.loads(raw) else 'single old_string')] += 1

print("A. identical old_string failed, then succeeded")
for k, v in A.items():
    print(f"{v:4d}  {k}")
if gaps:
    print(f"      gap fail->success: median {statistics.median(gaps):.0f}s, p90 {sorted(gaps)[int(len(gaps)*0.9)]:.0f}s")
print("\nB. retry differs by whitespace only")
for k, v in B.most_common():
    print(f"{v:4d}  {k}")
print("   by call mode:", dict(Bmode))
print("   file extension of the leading-indentation rows:", {e: n for (li, e), n in Bext.most_common() if li})
