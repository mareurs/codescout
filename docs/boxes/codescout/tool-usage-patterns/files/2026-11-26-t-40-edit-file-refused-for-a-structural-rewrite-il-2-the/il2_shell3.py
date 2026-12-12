import json, re, sqlite3, sys, random
from collections import Counter
con = sqlite3.connect("file:/home/marius/work/claude/codescout/.codescout/usage.db?mode=ro", uri=True)
def js(s):
    try: return json.loads(s) if s else {}
    except ValueError: return {}
W = re.compile(r"\b(sed|perl|python3?|awk|tee|cat\s*>|git apply|patch)\b")
# real write: sed -i, perl -i/-pi, redirect > or >> to a path, tee, git apply, patch, python open(...,'w') / write_text
REAL = re.compile(r"(\bsed\s+(-[a-zA-Z]*i|--in-place)|\bperl\s+-[a-zA-Z]*i|\btee\b|\bgit apply\b|\bpatch\b|>>?\s*[\w./~$-]|write_text|open\([^)]*['\"][wa]b?['\"])")
from collections import Counter
BYS = Counter()
def run(first, last):
    BYS.clear()
    rows = [r for r in con.execute("SELECT id, session_id, input_json FROM tool_calls WHERE tool_name='edit_file' AND date(called_at) BETWEEN ? AND ? ORDER BY id", (first, last)).fetchall() if re.search(r'\.(rs|py|ts|js|sh)\b', (js(r[2]).get('path') or ''))]
    n = len(rows); loose = 0; real = 0; ex = []
    for rid, sid, inp in rows:
        after = con.execute("SELECT tool_name, input_json FROM tool_calls WHERE session_id=? AND id>? ORDER BY id LIMIT 3", (sid, rid)).fetchall()
        hit = None
        for t, ni in after:
            if t == "edit_file": break
            if t == "edit_code": break
            if t == "run_command":
                c = js(ni).get("command") or ""
                if W.search(c):
                    hit = c; break
        if hit:
            loose += 1
            if REAL.search(hit) and re.search(r'\.(rs|py|ts|js|sh)\b', hit):
                real += 1; BYS[sid] += 1
            elif len(ex) < 6: ex.append(hit[:110].replace("\n", " "))
    print(f"{first}..{last}: edit_file {n}; loose shell {loose} ({100*loose/n:.1f}%); real write {real} ({100*real/n:.1f}%)")
    tot=sum(BYS.values()); top=BYS.most_common(5)
    print('   sessions with real write:', len(BYS), 'top5 share:', round(100*sum(c for _,c in top)/max(tot,1)), '%', [c for _,c in top])
    for e in ex: print("   not-write example:", e)
run("2026-11-10", "2026-11-26")
run("2026-11-28", "2026-12-11")
