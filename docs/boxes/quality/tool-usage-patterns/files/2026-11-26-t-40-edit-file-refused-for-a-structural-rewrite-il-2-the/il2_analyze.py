"""IL-2 (edit_file refused for a structural rewrite of source): population, shape and what follows.

    python3 -I il2_analyze.py [usage.db] [first-day]

Reads usage.db read-only. For each `il2_structural_edit` refusal:
  shape      pure-insert (new longer, old is a short anchor) / delete (new empty) / replace
  ext        file extension
  next call  of the same session, within 3 calls: edit_code (with its action and outcome),
             edit_file on the same path (a retry: smaller or same), run_command (a shell
             route around the gate), other
Blind spots: input_json is empty for rows a server without --debug wrote; parallel calls of one
message are recorded in an order the session did not choose; "next 3 calls" is a window, not
causation.
"""
import json
import os
import re
import sqlite3
import sys
from collections import Counter

DB = sys.argv[1] if len(sys.argv) > 1 else ".codescout/usage.db"
FIRST = sys.argv[2] if len(sys.argv) > 2 else "0000"
con = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)


def js(s):
    try:
        return json.loads(s) if s else {}
    except ValueError:
        return {}


def shape(old, new):
    if not new:
        return "delete"
    if len(old.splitlines()) <= 2 and new.count("\n") > old.count("\n"):
        return "pure-insert"
    return "replace"


rows = con.execute(
    "SELECT id, session_id, called_at, input_json, error_msg FROM tool_calls"
    " WHERE err_family='il2_structural_edit' AND date(called_at) >= ? ORDER BY id",
    (FIRST,),
).fetchall()

n = len(rows)
no_input = 0
by_shape, by_ext, by_kw = Counter(), Counter(), Counter()
nxt = Counter()
edit_code_actions = Counter()
edit_code_outcome = Counter()
retry_same = 0
retry_smaller = 0
shell_route = Counter()
sizes = []
batch = 0
for rid, sid, at, inp, msg in rows:
    d = js(inp)
    m = re.search(r'\(("[^"]+"|\'[^\']+\')\)', msg or "")
    by_kw[m.group(1) if m else "?"] += 1
    path = d.get("path") or ""
    by_ext[os.path.splitext(path)[1] or "(none)"] += 1
    if "edits" in d:
        batch += 1
    old, new = d.get("old_string") or "", d.get("new_string") or ""
    if not inp:
        no_input += 1
    elif "edits" not in d:
        by_shape[shape(old, new)] += 1
        sizes.append(len(old.splitlines()) + len(new.splitlines()))
    after = con.execute(
        "SELECT tool_name, input_json, outcome FROM tool_calls WHERE session_id=? AND id>? ORDER BY id LIMIT 3",
        (sid, rid),
    ).fetchall()
    label = "other"
    for tool, ni, outcome in after:
        e = js(ni)
        if tool == "edit_code":
            label = "edit_code"
            edit_code_actions[e.get("action", "?")] += 1
            edit_code_outcome[outcome] += 1
            break
        if tool == "edit_file" and (e.get("path") == path):
            label = "edit_file-retry"
            retry_same += 1
            nn = (e.get("new_string") or "") + (e.get("old_string") or "")
            if nn and len(nn) < len(old) + len(new):
                retry_smaller += 1
            break
        if tool == "run_command":
            c = (e.get("command") or "")
            if re.search(r"\b(sed|perl|python3?|awk|tee|cat\s*>|git apply|patch)\b", c):
                label = "run_command-write-route"
                shell_route[c.split()[0] if c.split() else "?"] += 1
                break
    nxt[label] += 1

print(f"db={DB} first-day={FIRST} il2 refusals={n} (rows without input_json: {no_input}, edits[] batches: {batch})")
print("shape (single edits with input):", dict(by_shape))
if sizes:
    sizes.sort()
    print(f"changed lines old+new: median {sizes[len(sizes)//2]}, p90 {sizes[int(len(sizes)*0.9)]}, max {sizes[-1]}")
print("extension:", by_ext.most_common(6))
print("keyword:", by_kw.most_common(6))
print("next call within 3:")
for k, v in nxt.most_common():
    print(f"  {k:26} {v:5} {100 * v / max(n, 1):5.1f}%")
print("edit_code actions after:", dict(edit_code_actions), "outcomes:", dict(edit_code_outcome))
print(f"edit_file retries on the same path: {retry_same}, of which with fewer bytes: {retry_smaller}")
print("shell write-route first words:", dict(shell_route))
