import sqlite3, glob, os, subprocess, collections, json, re
dbs = sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))
C="7ef24477e"; cache={}
def has(sha):
    if sha not in cache:
        cache[sha]=subprocess.run(["git","-C","/home/marius/work/claude/codescout","merge-base","--is-ancestor",C,sha],capture_output=True).returncode==0
    return cache[sha]
c=collections.Counter(); ex={}
for db in dbs:
    try:
        con=sqlite3.connect(f"file:{db}?mode=ro",uri=True)
        for sha,oj,ij in con.execute("select codescout_sha, output_json, input_json from tool_calls where tool_name='run_command' and called_at>='2026-11-21' and output_json like '%pending_ack%' and json_valid(output_json)"):
            if not sha: continue
            new=has(sha)
            try: o=json.loads(oj)
            except Exception: continue
            if isinstance(o,list): o=json.loads(o[0].get("text","{}")) if o and isinstance(o[0],dict) and "text" in o[0] and o[0]["text"].startswith("{") else {}
            if not isinstance(o,dict) or "pending_ack" not in o: continue
            r=re.sub(r"[0-9a-f]{8,}","<hex>",str(o.get("reason","")))[:110]
            c[(new,r)]+=1
            try: ex.setdefault((new,r),str(json.loads(ij).get("command",""))[:90])
            except Exception: pass
    except Exception: pass
print('permissive-default binaries:', sum(v for (n,_),v in c.items() if n), ' older binaries:', sum(v for (n,_),v in c.items() if not n))
for (n,k),v in c.most_common(10): print(f"{v:3d} {'NEW' if n else 'old'} {k}")
