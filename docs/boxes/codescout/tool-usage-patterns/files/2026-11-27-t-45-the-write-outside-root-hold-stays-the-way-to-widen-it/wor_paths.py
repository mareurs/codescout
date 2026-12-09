import sqlite3, json, glob, os, collections
dbs = sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))
c=collections.Counter(); ex={}
for db in dbs:
    try:
        con=sqlite3.connect(f"file:{db}?mode=ro",uri=True)
        for ij, oj, pr in con.execute("select input_json, output_json, project_root from tool_calls where called_at>='2026-11-21' and tool_name in ('create_file','edit_file','edit_code') and output_json like '%pending_ack%' and output_json like '%outside the project root%'"):
            try: p=json.loads(ij).get("path","")
            except Exception: continue
            if not isinstance(p,str): continue
            if p.startswith("/dev/shm"): k="/dev/shm (scratch)"
            elif "/.cache/" in p or "cc-tmp" in p or p.startswith("/tmp"): k="tmp/cache scratch"
            elif p.startswith("/home/marius/work/"): k="a sibling directory under ~/work"
            elif p.startswith("/home/marius/.claude"): k="~/.claude config"
            elif p.startswith("/home/marius/"): k="elsewhere under ~"
            else: k="other: "+p[:30]
            c[k]+=1; ex.setdefault(k,p)
    except Exception: pass
for k,v in c.most_common(): print(f"{v:4d} {k}   e.g. {ex[k][:80]}")
