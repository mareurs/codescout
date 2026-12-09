import json
import sqlite3
from collections import Counter

con = sqlite3.connect("file:.codescout/usage.db?mode=ro", uri=True)
ids = [r[0] for r in con.execute(
    "SELECT id FROM tool_calls WHERE err_family='il1_read_overlaps_symbol' ORDER BY id")]
nxt = Counter()
same_range_forced = 0
total = 0
for rid in ids:
    a = con.execute("SELECT session_id, input_json FROM tool_calls WHERE id=?", (rid,)).fetchone()
    b = con.execute(
        "SELECT tool_name, input_json, outcome FROM tool_calls WHERE session_id=? AND id>? ORDER BY id LIMIT 1",
        (a[0], rid),
    ).fetchone()
    if not b:
        nxt["(no next call)"] += 1
        continue
    total += 1
    tool, binp, outcome = b
    label = tool
    if tool == "read_file":
        try:
            ai, bi = json.loads(a[1]), json.loads(binp)
            forced = bi.get("force") in (True, "true", 1)
            same = ai.get("path") == bi.get("path")
            label = "read_file+force" if forced else "read_file(no force)"
            if forced and same:
                same_range_forced += 1
        except Exception:
            pass
    nxt[label] += 1
print("il1 refusals:", len(ids), "with a next call:", total)
for k, v in nxt.most_common(8):
    print(f"{v:5} {100 * v / len(ids):5.1f}%  {k}")
print("of which same path re-read with force:", same_range_forced)
