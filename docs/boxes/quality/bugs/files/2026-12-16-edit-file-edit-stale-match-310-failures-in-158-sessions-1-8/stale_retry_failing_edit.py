"""How does an agent recover from edit_stale_match? Re-run of stale_retry.py with the FAILING edit.

stale_retry.py compared the first old_string of each call. A batch aborts on the one edit that
missed, and the error names it (`edit[k]:` / `edits[k]:`), so for a batch whose failing edit is not
the first, that comparison described an edit that passed. Here the failing edit is taken from the
index in the error; the retry is the next successful edit_file of the same file within 10 minutes,
and its best-matching old_string is compared. The old first-edit breakdown is printed for the same
rows, to show the difference.

Read-only. Usage: python3 -I stale_retry_failing_edit.py <usage.db> <project-root>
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
WINDOW = 600

Q = """
SELECT called_at, session_id, tool_name, outcome, err_family,
       json_extract(input_json,'$.path'), json_extract(input_json,'$.workspace'), input_json, error_msg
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


def edit_list(raw):
    """The call as a list of edit dicts: a batch's edits, or the single old_string as one item."""
    try:
        j = json.loads(raw)
    except Exception:
        return None, []
    e = j.get("edits")
    if isinstance(e, str):
        try:
            e = json.loads(e)
        except Exception:
            e = None
    if isinstance(e, list):
        return "batch", [x for x in e if isinstance(x, dict)]
    if isinstance(j.get("old_string"), str):
        return "single", [j]
    return None, []


def olds(items):
    return [x["old_string"] for x in items if isinstance(x.get("old_string"), str)]


def collapse(s):
    return re.sub(r"\s+", " ", s).strip()


def ws_kind(a, b):
    la, lb = a.split("\n"), b.split("\n")
    if "\r" in a or "\r" in b:
        return "CRLF"
    if len(la) != len(lb):
        return "different line count"
    kinds = set()
    for x, y in zip(la, lb):
        if x == y:
            continue
        if x.rstrip() != y.rstrip():
            kinds.add("leading indentation" if x.strip() == y.strip() else "spacing inside a line")
        else:
            kinds.add("trailing whitespace")
    return " + ".join(sorted(kinds)) or "other"


def classify(a, b):
    r = difflib.SequenceMatcher(None, a, b).ratio()
    if a == b:
        return "identical"
    if collapse(a) == collapse(b):
        return "whitespace only"
    if b in a:
        return "shorter piece of the failing one"
    if a in b:
        return "longer (failing one was a piece of it)"
    if r >= 0.6:
        return "similar (ratio >= 0.6)"
    return "different text (ratio < 0.6)"


rows = [(ts(r[0]),) + r[1:] for r in con.execute(Q)]
by_sid = {}
for r in rows:
    by_sid.setdefault(r[1], []).append(r)

res = Counter()
ws_kinds = {"batch": Counter(), "single": Counter()}
new_by_mode = {"batch": Counter(), "single": Counter()}
old_by_mode = {"batch": Counter(), "single": Counter()}
for sid, rs in by_sid.items():
    for i, (t, _, tool, outcome, fam, p, ws, raw, err) in enumerate(rs):
        if not (tool == "edit_file" and fam == "edit_stale_match"):
            continue
        f = absf(p, ws)
        res["stale rows"] += 1
        nxt = None
        for (t2, _, tool2, out2, fam2, p2, ws2, raw2, _e) in rs[i + 1:]:
            if t2 - t > WINDOW:
                break
            if absf(p2, ws2) != f:
                continue
            if tool2 in ("edit_file", "edit_code") and out2 == "success":
                nxt = (tool2, raw2)
                break
        if nxt is None:
            res["not recovered by an edit of the file within 10 min"] += 1
            continue
        if nxt[0] != "edit_file":
            res["recovered by edit_code (not compared)"] += 1
            continue
        mode, fitems = edit_list(raw)
        _, ritems = edit_list(nxt[1])
        fo, ro = olds(fitems), olds(ritems)
        if mode is None or not fo or not ro:
            res["no old_string on one side (heading grammar or unreadable)"] += 1
            continue
        res["compared"] += 1
        # The edit the error names. Without an index (single call), the only old_string.
        m = re.match(r"edits?\[(\d+)\]", err or "")
        k = int(m.group(1)) if m else 0
        if k >= len(fitems) or not isinstance(fitems[k].get("old_string"), str):
            res["failing index names an item without old_string (not compared)"] += 1
            res["compared"] -= 1
            continue
        bad = fitems[k]["old_string"]
        res["  failing edit is the first one" if k == 0 else "  failing edit is a later one"] += 1
        # NEW: the failing edit against the best-matching old_string of the retry.
        best = max(ro, key=lambda x: difflib.SequenceMatcher(None, bad, x).ratio())
        new_by_mode[mode][classify(bad, best)] += 1
        if collapse(bad) == collapse(best) and bad != best:
            ws_kinds[mode][ws_kind(bad, best)] += 1
        # OLD: first old_string against first old_string, for the same rows.
        old_by_mode[mode][classify(fo[0], ro[0])] += 1

for k, v in res.items():
    print(f"{v:4d}  {k}")
for mode in ("batch", "single"):
    n = sum(new_by_mode[mode].values())
    print(f"\n{mode}: {n} compared rows")
    print("  failing edit vs best match in the retry (NEW)        |  first old_string vs first (OLD, as stale_retry.py)")
    keys = sorted(set(new_by_mode[mode]) | set(old_by_mode[mode]))
    for k in keys:
        print(f"  {k:<42} {new_by_mode[mode][k]:4d}   |  {old_by_mode[mode][k]:4d}")
    print(f"  whitespace-only rows by kind ({mode}):", dict(ws_kinds[mode].most_common()))
