"""Measure what an IL-1 refusal costs and buys, to judge a lenient variant that serves the range.

For each `il1_read_overlaps_symbol` refusal, look at the next 3 calls of the same session:
  forced-reread      read_file on the same path with force=true       (a turn the refusal wasted)
  other-range-read   read_file on the same path, no force              (an adapted read)
  symbols-same-file  symbols with a path or name on the same file     (the redirect worked)
  other              anything else
Then, for the symbols class, compare the bytes `symbols` returned with the bytes the requested
range would have cost (lines asked x the median bytes per line of forced source reads).
Caveat: parallel calls of one message are recorded in an order the session did not choose.
"""
import json
import sqlite3
import statistics
import sys
from collections import Counter

DB = sys.argv[1] if len(sys.argv) > 1 else ".codescout/usage.db"
SINCE = sys.argv[2] if len(sys.argv) > 2 else "0000"
SRC = (".rs", ".py", ".ts", ".tsx", ".js", ".kt", ".java", ".go", ".cs", ".c", ".cpp", ".h")
con = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)


def js(s):
    try:
        return json.loads(s) if s else {}
    except ValueError:
        return {}


# median bytes per line of a forced source range read (the price of "serve the range")
bpl = []
for inp, ob in con.execute(
    "SELECT input_json, output_bytes FROM tool_calls WHERE tool_name='read_file' AND outcome='success'"
    " AND input_json LIKE '%force%' AND output_bytes > 0"
):
    d = js(inp)
    p = d.get("path") or ""
    if p.endswith(SRC) and d.get("force") in (True, "true", 1) and "start_line" in d and "end_line" in d:
        try:
            span = int(d["end_line"]) - int(d["start_line"]) + 1
        except (TypeError, ValueError):
            continue
        if span > 0:
            bpl.append(ob / span)
BPL = statistics.median(bpl) if bpl else 45.0

cls = Counter()
wasted_retry_bytes = []
sym_vs_range = []
refusals = con.execute(
    "SELECT id, session_id, input_json FROM tool_calls WHERE err_family='il1_read_overlaps_symbol'"
    " AND called_at >= ? ORDER BY id", (SINCE,)
).fetchall()
for rid, sid, inp in refusals:
    a = js(inp)
    path = a.get("path") or ""
    try:
        asked = int(a["end_line"]) - int(a["start_line"]) + 1
    except (KeyError, TypeError, ValueError):
        asked = None
    nxt = con.execute(
        "SELECT tool_name, input_json, output_bytes, outcome FROM tool_calls"
        " WHERE session_id=? AND id>? ORDER BY id LIMIT 3", (sid, rid)
    ).fetchall()
    label, got = "other", None
    for tool, ni, ob, outcome in nxt:
        d = js(ni)
        if tool == "read_file" and d.get("path") == path:
            if d.get("force") in (True, "true", 1):
                label, got = "forced-reread", ob
            else:
                label, got = "other-range-read", ob
            break
        if tool == "symbols" and (path in (d.get("path") or "") or (d.get("path") or "") == path):
            label, got = "symbols-same-file", ob
            break
    cls[label] += 1
    if label == "forced-reread" and got:
        wasted_retry_bytes.append(got)
    if label == "symbols-same-file" and got and asked:
        sym_vs_range.append((got, asked * BPL))

n = len(refusals)
print(f"db={DB} since={SINCE} refusals={n}  median bytes/line of a forced source read={BPL:.0f}")
for k, v in cls.most_common():
    print(f"  {k:18} {v:5} {100 * v / max(n, 1):5.1f}%")
print(f"turns the refusal wasted (forced-reread): {cls['forced-reread']} ({100 * cls['forced-reread'] / max(n, 1):.1f}% of refusals)")
if sym_vs_range:
    less = sum(1 for g, r in sym_vs_range if g < r)
    ratios = [g / r for g, r in sym_vs_range if r > 0]
    print(f"symbols-same-file with a known asked range: {len(sym_vs_range)}")
    print(f"  symbols returned FEWER bytes than the asked range: {less} ({100 * less / len(sym_vs_range):.0f}%)")
    print(f"  median symbols/range byte ratio: {statistics.median(ratios):.2f}  (below 1 = the redirect saved bytes)")
    print(f"  total symbols bytes {sum(g for g, _ in sym_vs_range)}  vs estimated range bytes {int(sum(r for _, r in sym_vs_range))}")
