"""IL-2: what the retry after a refusal looks like, and how a refused `edits[]` batch differs.

Split by single edit vs batch. For each refusal: the next edit_file call on the same path within 3
calls (the retry): its outcome, whether it was refused again, whether its old_string is one line,
whether it carries a definition keyword in its new_string, whether it is smaller. Also: sessions
with 3+ refusals in one hour (a loop), and the next edit_code call's outcome.
"""
import json
import re
import sqlite3
import sys
from collections import Counter, defaultdict

DB = sys.argv[1] if len(sys.argv) > 1 else ".codescout/usage.db"
FIRST = sys.argv[2] if len(sys.argv) > 2 else "2026-11-10"
con = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)
KW = re.compile(r"\b(fn|def|struct|enum|impl|class|trait)\s")


def js(s):
    try:
        return json.loads(s) if s else {}
    except ValueError:
        return {}


rows = con.execute(
    "SELECT id, session_id, called_at, input_json FROM tool_calls WHERE err_family='il2_structural_edit'"
    " AND date(called_at) >= ? ORDER BY id", (FIRST,)
).fetchall()
res = {"single": defaultdict(Counter), "batch": defaultdict(Counter)}
loops = defaultdict(list)
for rid, sid, at, inp in rows:
    d = js(inp)
    kind = "batch" if "edits" in d else "single"
    path = d.get("path") or ""
    loops[(sid, at[:13])].append(rid)
    c = res[kind]
    c["n"]["all"] += 1
    nxt = con.execute(
        "SELECT tool_name, input_json, outcome, err_family FROM tool_calls WHERE session_id=? AND id>? ORDER BY id LIMIT 3",
        (sid, rid),
    ).fetchall()
    first_ef = next(((t, i, o, f) for t, i, o, f in nxt if t == "edit_file" and js(i).get("path") == path), None)
    if first_ef:
        _, i, o, f = first_ef
        e = js(i)
        c["retry outcome"][f"{o}{'/' + f if f else ''}"] += 1
        batch_retry = "edits" in e
        c["retry shape"]["batch" if batch_retry else "single"] += 1
        if not batch_retry:
            old, new = e.get("old_string") or "", e.get("new_string") or ""
            c["retry old one-line"]["yes" if "\n" not in old else "no"] += 1
            c["retry new has keyword"]["yes" if KW.search(new) else "no"] += 1
    ec = next(((t, i, o) for t, i, o, f in nxt if t == "edit_code"), None)
    if ec:
        c["edit_code outcome"][ec[2]] += 1

for kind in ("single", "batch"):
    print(f"== {kind}: refusals {res[kind]['n']['all']}")
    for k, v in res[kind].items():
        if k != "n":
            print(f"  {k}: {dict(v)}")
hot = sorted(((len(v), k) for k, v in loops.items()), reverse=True)[:5]
print("most refusals by one session in one hour:", hot)
print("sessions-hours with 3+ refusals:", sum(1 for v in loops.values() if len(v) >= 3), "of", len(loops))
