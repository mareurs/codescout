import sqlite3, glob, os, subprocess, collections
dbs = sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))
C="c864fb5d8"; cache={}
def has(sha):
    if sha not in cache:
        cache[sha] = subprocess.run(["git","-C","/home/marius/work/claude/codescout","merge-base","--is-ancestor",C,sha],capture_output=True).returncode==0
    return cache[sha]
out=collections.Counter(); calls=collections.Counter()
for db in dbs:
    try:
        con=sqlite3.connect(f"file:{db}?mode=ro",uri=True)
        for sha,fam,tool,n in con.execute("select codescout_sha, err_family, tool_name, count(*) from tool_calls where called_at>='2026-11-25' group by 1,2,3"):
            if not sha: continue
            new=has(sha)
            calls[new]+=n
            if fam=="librarian_managed_artifact": out[(new,tool)]+=n
    except Exception: pass
print("calls since 2026-11-25: with the narrowing", calls[True], "without", calls[False])
for k,v in sorted(out.items()): print(("narrowed" if k[0] else "old"), k[1], v)
