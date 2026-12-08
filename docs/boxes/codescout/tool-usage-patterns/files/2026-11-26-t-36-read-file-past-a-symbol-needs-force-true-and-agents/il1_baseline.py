"""IL-1 baseline, per day: the population metrics that need no marker in the answer.

    python3 il1_baseline.py [usage.db] [first-day]

A change that stops refusing source range reads leaves no `il1_read_overlaps_symbol` row, so the
comparison reads what the agent does instead: how many source range reads, how many carry
`force`, how many bytes one returns, how many `symbols` calls a session makes, and how many calls
a session needs. Source = the extensions in SRC; a path that is not one of them is not counted.
"""
import json
import sqlite3
import sys
from collections import defaultdict

DB = sys.argv[1] if len(sys.argv) > 1 else ".codescout/usage.db"
FIRST = sys.argv[2] if len(sys.argv) > 2 else "2026-11-10"
SRC = (".rs", ".py", ".ts", ".tsx", ".js", ".kt", ".java", ".go", ".cs", ".c", ".cpp", ".h")
con = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)


def js(s):
    try:
        return json.loads(s) if s else {}
    except ValueError:
        return {}


day = defaultdict(lambda: defaultdict(int))
sess = defaultdict(set)
for d, tool, sid, inp, ob, outcome, fam in con.execute(
    "SELECT date(called_at), tool_name, session_id, input_json, output_bytes, outcome, err_family"
    " FROM tool_calls WHERE tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%' AND date(called_at) >= ?", (FIRST,)
):
    m = day[d]
    m["calls"] += 1
    sess[d].add(sid)
    if tool == "symbols":
        m["symbols"] += 1
    if tool != "read_file":
        continue
    m["read_file"] += 1
    if fam == "il1_read_overlaps_symbol":
        m["il1_refusals"] += 1
    p = js(inp)
    path = p.get("path") or ""
    if path.endswith(SRC) and "start_line" in p and "end_line" in p:
        m["src_range"] += 1
        if p.get("force") in (True, "true", 1):
            m["src_range_forced"] += 1
        if outcome == "success" and ob:
            m["src_range_ok"] += 1
            m["src_range_bytes"] += ob

hdr = f"{'day':10} {'calls':>6} {'sess':>5} {'c/sess':>6} {'sym/sess':>8} {'srcrng':>6} {'forced%':>7} {'B/read':>7} {'il1ref':>6}"
print(f"db={DB}"); print(hdr)
tot = defaultdict(int)
for d in sorted(day):
    m, s = day[d], max(len(sess[d]), 1)
    for k, v in m.items():
        tot[k] += v
    fp = 100 * m["src_range_forced"] / m["src_range"] if m["src_range"] else 0
    bpr = m["src_range_bytes"] // m["src_range_ok"] if m["src_range_ok"] else 0
    print(f"{d:10} {m['calls']:6} {len(sess[d]):5} {m['calls'] / s:6.1f} {m['symbols'] / s:8.2f} {m['src_range']:6} {fp:7.1f} {bpr:7} {m['il1_refusals']:6}")
n_sess = sum(len(v) for v in sess.values())
print(f"TOTAL calls={tot['calls']} sessions(day-sum)={n_sess} calls/session={tot['calls'] / max(n_sess, 1):.1f}"
      f" symbols/session={tot['symbols'] / max(n_sess, 1):.2f} src_range_reads={tot['src_range']}"
      f" forced={100 * tot['src_range_forced'] / max(tot['src_range'], 1):.1f}% il1_refusals={tot['il1_refusals']}")
