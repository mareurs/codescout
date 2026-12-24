"""Repeat opens of a box per session: bytes of the first open against the later ones.

    python3 repeat_opens.py .codescout/usage.db [LO] [HI]

Left out: hook callers, the bare key `bugs` (a companion hook opens it with --json at each subagent
start, and rows before 2026-12-02 do not name the caller), Codex sessions (ids 01a...: they always get
the readme), and rows whose stored preview is JSON (known only since 2026-12-22).
"""
import collections, json, sqlite3, statistics, sys
from datetime import datetime

db = sys.argv[1]
lo = sys.argv[2] if len(sys.argv) > 2 else "2026-11-28 08:42"  # output_bytes on box rows starts here
hi = sys.argv[3] if len(sys.argv) > 3 else "9999"
rows = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=20).execute(
    "select called_at, output_bytes, cc_session_id, input_json, project_root, output_json from tool_calls"
    " where tool_name='call:box' and outcome='success' and output_bytes is not null"
    " and cc_session_id is not null and called_at>=? and called_at<? order by called_at, id", (lo, hi))
opens = collections.defaultdict(list)
for at, size, session, raw, root, out in rows:
    call = json.loads(raw)
    if call.get("verb") != "open" or call.get("key") in (None, "bugs") or call.get("caller") == "hook":
        continue
    if session.startswith(("01a", "0e5e0000")):  # Codex; the test session of 2026-12-24
        continue
    opens[(session, root, call["key"])].append((datetime.fromisoformat(at), size, out or ""))
gaps = collections.defaultdict(list)
for seen in opens.values():
    for before, now in zip(seen, seen[1:]):
        if now[2].startswith('{"preview":"{'):
            continue
        minutes = (now[0] - before[0]).total_seconds() / 60
        gaps["<=10m" if minutes <= 10 else "<=60m" if minutes <= 60 else ">60m"].append((seen[0][1], now[1]))
for name in ("<=10m", "<=60m", ">60m"):
    if pairs := gaps[name]:
        print(name, "repeats", len(pairs), "median first", statistics.median(a for a, _ in pairs),
              "median later", statistics.median(b for _, b in pairs), "net saved", sum(a - b for a, b in pairs))
