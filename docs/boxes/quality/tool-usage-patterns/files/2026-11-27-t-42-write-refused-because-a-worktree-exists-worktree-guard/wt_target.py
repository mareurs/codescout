import sqlite3, json, sys, glob, os, collections
dbs = sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))
since = sys.argv[1]
c = collections.Counter(); ex=[]
for db in dbs:
    try:
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        rows = con.execute("select id, tool_name, cc_session_id, input_json, err_family, project_root from tool_calls where called_at >= ? and cc_session_id is not null order by cc_session_id, id", (since,)).fetchall()
    except Exception: continue
    by = collections.defaultdict(list)
    for r in rows: by[r[2]].append(r)
    for s, rs in by.items():
        for i, r in enumerate(rs[:-1]):
            if r[4] != "worktree_activate_required": continue
            nxt = rs[i+1]
            try: inp = json.loads(nxt[3]) if nxt[3] else {}
            except Exception: continue
            if not isinstance(inp, dict) or nxt[1] != r[1] or "workspace" not in inp: continue
            ws = str(inp["workspace"]); pr = r[5] or ""
            if "/.worktrees/" in ws or "worktrees/" in ws: c["pin -> a worktree"] += 1
            elif ws.rstrip("/") == pr.rstrip("/"): c["pin -> the same root the refusal named (main checkout)"] += 1
            else:
                c["pin -> other"] += 1
                if len(ex) < 4: ex.append((ws, pr))
for k, v in c.most_common(): print(f"{v:5d} {k}")
print(ex)
