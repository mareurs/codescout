import sqlite3, json, sys, glob, os, collections, re
dbs = sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))
since = sys.argv[1]
c = collections.Counter(); tools = collections.Counter(); kind = collections.Counter(); n = 0
for db in dbs:
    try:
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        rows = con.execute("select id, tool_name, cc_session_id, input_json, err_family, error_msg from tool_calls where called_at >= ? and cc_session_id is not null order by cc_session_id, id", (since,)).fetchall()
    except Exception: continue
    by = collections.defaultdict(list)
    for r in rows: by[r[2]].append(r)
    for s, rs in by.items():
        for i, r in enumerate(rs):
            if r[4] != "librarian_managed_artifact": continue
            n += 1; tools[r[1]] += 1
            m = (r[5] or "")
            k = "ledger" if "a ledger" in m[:200] else ("stamped" if "stamped" in m[:200] else "other")
            kind[k] += 1
            nxt = rs[i+1] if i+1 < len(rs) else None
            if nxt is None: c["session ends"] += 1; continue
            t = nxt[1]
            if t in ("doc", "call:doc"): c["doc (the route named)"] += 1
            elif t == "edit_file" and r[1] == "edit_file": c["edit_file again"] += 1
            elif t == "run_command": c["run_command (shell write?)"] += 1
            elif t in ("read_file","symbols","grep","tree"): c["read"] += 1
            else: c["other: "+t] += 1
print("refusals", n); print(tools.most_common(6)); print(kind.most_common())
for k, v in c.most_common(): print(f"{v:5d} {k}")
