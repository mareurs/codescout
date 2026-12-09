import sqlite3, json, sys, glob, os, collections
dbs = sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))
since = sys.argv[1]; c = collections.Counter(); ex=[]
for db in dbs:
    try:
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        rows = con.execute("select tool_name, input_json, project_root from tool_calls where called_at >= ? and err_family='worktree_activate_required'", (since,)).fetchall()
    except Exception: continue
    for t, ij, pr in rows:
        try: inp = json.loads(ij)
        except Exception: c["input not json"] += 1; continue
        p = inp.get("path") or inp.get("file") or ""
        if not isinstance(p, str) or not p: c[f"no path ({t})"] += 1; continue
        if "/.worktrees/" in p or "worktrees/" in p: c["path inside a linked worktree"] += 1
        elif p.startswith("/") and (pr or "") and p.startswith(pr.rstrip("/") + "/"): c["absolute path inside the active root"] += 1
        elif not p.startswith("/"): c["relative path (resolves against the active root)"] += 1
        else:
            c["absolute path elsewhere"] += 1
            if len(ex) < 3: ex.append(p)
for k, v in c.most_common(): print(f"{v:5d} {k}")
print(ex)
