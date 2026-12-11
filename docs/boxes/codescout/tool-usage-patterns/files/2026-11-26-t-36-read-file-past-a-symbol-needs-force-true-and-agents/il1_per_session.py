"""IL-1 review: symbols calls per session, by session length, before and after f4d04ddac.

    python3 -I il1_per_session.py [usage.db] [client_name]

With a client name (for example `claude-code`) only that client's rows count: the `timing`
measurement client and `codex-mcp-client` change the symbols share by themselves.

A session is a `session_id` (as in il1_baseline.py), counting rows whose tool_name is not `call:*`.
Regime of a session = whether ALL its known codescout_sha values include f4d04ddac ("new"), none
("old"), else "mixed" (dropped). Sessions start 2026-11-10 or later. Rows without codescout_sha: dropped.
Read-only on the database.
"""
import json, sqlite3, statistics as st, subprocess, sys
from collections import defaultdict

DB = sys.argv[1] if len(sys.argv) > 1 else ".codescout/usage.db"
COMMIT = "f4d04ddac"
CLIENT = sys.argv[2] if len(sys.argv) > 2 else None
SRC = (".rs", ".py", ".ts", ".tsx", ".js", ".kt", ".java", ".go", ".cs", ".c", ".cpp", ".h")
con = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)
anc = {}
def inc(sha):
    if sha not in anc:
        r = subprocess.run(["git", "merge-base", "--is-ancestor", COMMIT, sha], capture_output=True)
        anc[sha] = {0: True, 1: False}.get(r.returncode)
    return anc[sha]

S = defaultdict(lambda: {"calls": 0, "sym": 0, "rng": 0, "shas": set(), "day": None, "agent": False})
for sid, tool, sha, inp, day, agent in con.execute(
    "select session_id, tool_name, codescout_sha, input_json, date(called_at), agent_id from tool_calls"
    " where tool_name not like 'call:%' and date(called_at) >= '2026-11-10'"
    + (" and client_name = ?" if CLIENT else ""), ((CLIENT,) if CLIENT else ())):
    s = S[sid]
    s["calls"] += 1
    if s["day"] is None or day < s["day"]:
        s["day"] = day
    if sha:
        s["shas"].add(sha)
    if agent:
        s["agent"] = True
    if tool == "symbols":
        s["sym"] += 1
    elif tool == "read_file" and inp:
        try:
            p = json.loads(inp)
        except ValueError:
            continue
        if (p.get("path") or "").endswith(SRC) and "start_line" in p and "end_line" in p:
            s["rng"] += 1

BUCKETS = [(1, 19), (20, 49), (50, 99), (100, 199), (200, 399), (400, 10**9)]
def regime(s):
    v = {inc(x) for x in s["shas"]}
    v.discard(None)
    if not v: return None
    return "new" if v == {True} else "old" if v == {False} else "mixed"

rows = defaultdict(list)
cnt = defaultdict(int)
for sid, s in S.items():
    r = regime(s)
    cnt[r] += 1
    if r in ("old", "new"):
        rows[r].append(s)
print("sessions by regime:", dict(cnt))
for r in ("old", "new"):
    ag = sum(1 for s in rows[r] if s["agent"])
    print(f"{r}: {len(rows[r])} sessions, days {min(s['day'] for s in rows[r])}..{max(s['day'] for s in rows[r])}, with agent_id {ag}")
print(f"\n{'bucket':>9} | {'regime':>6} {'n':>5} {'calls':>7} {'sym/sess med':>12} {'sym/100 calls':>13} {'rng/100 calls':>13} {'sess w/ 0 sym %':>15}")
for lo, hi in BUCKETS:
    for r in ("old", "new"):
        b = [s for s in rows[r] if lo <= s["calls"] <= hi]
        if not b:
            print(f"{lo:>4}-{hi if hi < 10**9 else 'inf':>4} | {r:>6} {0:>5}")
            continue
        c = sum(s["calls"] for s in b); y = sum(s["sym"] for s in b); g = sum(s["rng"] for s in b)
        med = st.median(s["sym"] for s in b)
        z = 100 * sum(1 for s in b if s["sym"] == 0) / len(b)
        print(f"{lo:>4}-{hi if hi < 10**9 else 'inf':>4} | {r:>6} {len(b):>5} {c:>7} {med:>12.1f} {100*y/c:>13.2f} {100*g/c:>13.2f} {z:>15.1f}")
for r in ("old", "new"):
    b = rows[r]
    c = sum(s["calls"] for s in b)
    print(f"ALL {r}: sym/100 calls {100*sum(s['sym'] for s in b)/c:.2f}, rng/100 calls {100*sum(s['rng'] for s in b)/c:.2f}, median calls/session {st.median(s['calls'] for s in b):.0f}, median sym/session {st.median(s['sym'] for s in b):.1f}")
