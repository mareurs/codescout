"""List the identical-old_string stale-match retries that were the very next call (read-only).

Same selection as stale_deep.py section A, "nothing in between (the next call)", and the same
path and workspace argument. Prints one TSV row per pair:
fail_id retry_id cc_session_id agent_id fail_time retry_time gap_s mode path error_head

Usage: python3 -I cause46_pairs.py <usage.db> <project-root>
"""
import json
import sqlite3
import sys
from datetime import datetime

db, ROOT = sys.argv[1], sys.argv[2].rstrip("/")
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)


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


Q = """
SELECT id, called_at, session_id, cc_session_id, agent_id, tool_name, outcome, err_family,
       json_extract(input_json,'$.path'), json_extract(input_json,'$.workspace'), input_json, error_msg
FROM tool_calls WHERE session_id IS NOT NULL ORDER BY called_at, id
"""
by_sid = {}
for row in con.execute(Q):
    by_sid.setdefault(row[2], []).append(row)

n = 0
for sid, rs in by_sid.items():
    for i, r in enumerate(rs):
        (rid, at, _, ccs, aid, tool, outcome, fam, p, ws, raw, err) = r
        if not (tool == "edit_file" and fam == "edit_stale_match") or i + 1 >= len(rs):
            continue
        nx = rs[i + 1]
        (nid, nat, _, _, _, ntool, nout, _, np_, nws, nraw, _) = nx
        if not (ntool == "edit_file" and nout == "success" and absf(p, ws) == absf(np_, nws)):
            continue
        a, b = olds(raw), olds(nraw)
        if not a or not b or a[0] != b[0]:
            continue
        if (p, ws) != (np_, nws):
            continue
        gap = ts(nat) - ts(at)
        if gap > 600:
            continue
        mode = "batch" if "edits" in json.loads(raw) else "single"
        n += 1
        print("\t".join(str(x) for x in (
            rid, nid, ccs, aid, at, nat, f"{gap:.1f}", mode, p,
            (err or "")[:160].replace("\n", " "))))
print("pairs", n, file=sys.stderr)
