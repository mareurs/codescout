import sqlite3, json, sys, glob, os, collections
dbs = sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))
since = sys.argv[1]; c=collections.Counter(); tools=collections.Counter(); projs=collections.Counter(); n=0
for db in dbs:
    try:
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        rows = con.execute("select id, tool_name, cc_session_id, input_json, err_family, project_root from tool_calls where called_at >= ? and cc_session_id is not null order by cc_session_id, id", (since,)).fetchall()
    except Exception: continue
    by = collections.defaultdict(list)
    for r in rows: by[r[2]].append(r)
    for s, rs in by.items():
        for i, r in enumerate(rs):
            if r[4] != "write_blocked_read_only": continue
            n += 1; tools[r[1]] += 1; projs[(r[5] or "?").split("/")[-1]] += 1
            nxt = rs[i+1] if i+1 < len(rs) else None
            if nxt is None: c["session ends"] += 1; continue
            try: inp = json.loads(nxt[3]) if nxt[3] else {}
            except Exception: inp = {}
            if not isinstance(inp, dict): inp = {}
            if nxt[1] == r[1] and inp.get("ack"): c["same tool, ack replay"] += 1
            elif nxt[1] == r[1] and "workspace" in inp: c["same tool, workspace= pin"] += 1
            elif nxt[1] == r[1]: c["same tool again, no pin"] += 1
            elif nxt[1] == "workspace": c["workspace tool"] += 1
            elif nxt[1] == "run_command": c["run_command"] += 1
            else: c["other: "+nxt[1]] += 1
print("refusals", n, tools.most_common(5)); print(projs.most_common(5))
for k,v in c.most_common(): print(f"{v:5d} {k}")
