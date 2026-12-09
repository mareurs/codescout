import sqlite3, json, sys, glob, os, collections
dbs = sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))
since = sys.argv[1] if len(sys.argv) > 1 else "2026-11-21"
out = collections.Counter(); tools = collections.Counter(); gaps=[]
n = 0
for db in dbs:
    try:
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        rows = con.execute("select id, tool_name, called_at, cc_session_id, input_json, err_family from tool_calls where called_at >= ? and cc_session_id is not null order by cc_session_id, id", (since,)).fetchall()
    except Exception as e:
        continue
    by = collections.defaultdict(list)
    for r in rows: by[r[3]].append(r)
    for s, rs in by.items():
        for i, r in enumerate(rs):
            if r[5] != "worktree_activate_required": continue
            n += 1; tools[r[1]] += 1
            nxt = rs[i+1] if i+1 < len(rs) else None
            if nxt is None: out["session ends"] += 1; continue
            try: inp = json.loads(nxt[4]) if nxt[4] else {}
            except Exception: inp = {}
            if not isinstance(inp, dict): inp = {}
            if nxt[1] == r[1] and ("workspace" in inp):
                out["same tool, pinned workspace= (or ack replay)"] += 1
            elif nxt[1] == "workspace" and inp.get("action") == "activate":
                out["activate"] += 1
            elif nxt[1] == r[1]:
                out["same tool, no pin (refused again?)"] += 1 if nxt[5] == "worktree_activate_required" else 0
                if nxt[5] != "worktree_activate_required": out["same tool, no pin, other result"] += 1
            else:
                out["other tool: " + ("read" if nxt[1] in ("read_file","symbols","grep","tree","run_command") else nxt[1])] += 1
print("dbs", len(dbs), "refusals", n)
for k, v in out.most_common(): print(f"{v:5d}  {k}")
print("tools", tools.most_common(6))
