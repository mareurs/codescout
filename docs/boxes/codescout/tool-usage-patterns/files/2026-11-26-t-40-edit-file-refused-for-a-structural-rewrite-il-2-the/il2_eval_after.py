"""IL-2 evaluation helper (read-only). python3 -I il2_eval.py DB FIRST LAST
Counts edit_file calls of a window, how many have input_json, how many have a structural shape
(multi-line old/new with a definition keyword: approximation of the old gate), and what follows
within 3 calls of the same session: shell write route, edit_code, retry on same path."""
import json, re, sqlite3, sys
from collections import Counter

DB, FIRST, LAST = sys.argv[1], sys.argv[2], sys.argv[3]
con = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)
KW = re.compile(r"\b(fn|def|class|struct|enum|impl|trait|interface|function|type|mod|pub)\b")


def js(s):
    try:
        return json.loads(s) if s else {}
    except ValueError:
        return {}


def structural(d):
    pairs = []
    if "edits" in d and isinstance(d["edits"], list):
        pairs = [(e.get("old_string") or "", e.get("new_string") or "") for e in d["edits"]]
    else:
        pairs = [(d.get("old_string") or "", d.get("new_string") or "")]
    for o, n in pairs:
        if (o.count("\n") >= 1 or n.count("\n") >= 1) and (KW.search(o) or KW.search(n)):
            return True
    return False


rows = con.execute(
    "SELECT id, session_id, input_json, outcome, err_family FROM tool_calls WHERE tool_name='edit_file'"
    " AND date(called_at) BETWEEN ? AND ? ORDER BY id", (FIRST, LAST)).fetchall()
tot = len(rows)
with_input = sum(1 for r in rows if r[2])
stats = {"all": Counter(), "structural": Counter()}
counts = Counter()
for rid, sid, inp, outcome, fam in rows:
    d = js(inp)
    klass = ["all"]
    if inp and structural(d):
        klass.append("structural")
    after = con.execute(
        "SELECT tool_name, input_json FROM tool_calls WHERE session_id=? AND id>? ORDER BY id LIMIT 3",
        (sid, rid)).fetchall()
    label = "other"
    for tool, ni in after:
        e = js(ni)
        if tool == "edit_code":
            label = "edit_code"; break
        if tool == "edit_file" and e.get("path") == d.get("path"):
            label = "edit_file-retry"; break
        if tool == "run_command" and re.search(r"\b(sed|perl|python3?|awk|tee|cat\s*>|git apply|patch)\b", e.get("command") or ""):
            label = "shell-write"; break
    for k in klass:
        stats[k][label] += 1
        counts[k] += 1
print(f"window {FIRST}..{LAST}: edit_file calls {tot}, with input_json {with_input}")
for k in ("all", "structural"):
    n = counts[k]
    print(f"  {k}: {n} calls; next-3: " + ", ".join(f"{l} {c} ({100*c/max(n,1):.1f}%)" for l, c in stats[k].most_common()))
