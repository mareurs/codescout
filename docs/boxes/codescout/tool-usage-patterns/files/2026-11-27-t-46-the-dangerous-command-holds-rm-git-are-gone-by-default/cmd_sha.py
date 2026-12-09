import sqlite3, glob, os, subprocess, collections
dbs = sorted(glob.glob(os.path.expanduser("~/work/**/.codescout/usage.db"), recursive=True))
C="7ef24477e"; cache={}
def has(sha):
    if sha not in cache:
        cache[sha]=subprocess.run(["git","-C","/home/marius/work/claude/codescout","merge-base","--is-ancestor",C,sha],capture_output=True).returncode==0
    return cache[sha]
held=collections.Counter(); calls=collections.Counter()
for db in dbs:
    try:
        con=sqlite3.connect(f"file:{db}?mode=ro",uri=True)
        for sha,n in con.execute("select codescout_sha, count(*) from tool_calls where tool_name='run_command' and called_at>='2026-11-21' group by 1"):
            if sha: calls[has(sha)]+=n
        for sha,n in con.execute("select codescout_sha, count(*) from tool_calls where tool_name='run_command' and called_at>='2026-11-21' and output_json like '%pending_ack%' and json_valid(output_json) group by 1"):
            if sha: held[has(sha)]+=n
    except Exception: pass
print("run_command calls since 2026-11-21: permissive-default binaries", calls[True], "older", calls[False])
print("held (pending_ack): permissive-default", held[True], "older", held[False])
