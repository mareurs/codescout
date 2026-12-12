import json, re, sqlite3, sys
from collections import Counter
con = sqlite3.connect("file:/home/marius/work/claude/codescout/.codescout/usage.db?mode=ro", uri=True)
def js(s):
    try: return json.loads(s) if s else {}
    except ValueError: return {}
SRC = r'[\w./-]+\.(?:rs|py|ts|js|sh)\b'
# strict: the command rewrites a source file in place
STRICT = re.compile(r"(\bsed\s+(?:-[a-zA-Z]*\s+)*-[a-zA-Z]*i[^|;&]*" + SRC + r"|\bperl\s+-[a-zA-Z]*i[^|;&]*" + SRC
                    + r"|write_text\(|\.write\(|open\([^)]*,\s*['\"][wa]b?['\"]|\btee\s+(?!/dev/null)[^|;&]*" + SRC + r"|\bgit apply\b|\bpatch\b\s+(-\w+\s+)*" + SRC + r")")
def run(first, last):
    rows = [r for r in con.execute("SELECT id, session_id, input_json, outcome, err_family FROM tool_calls WHERE tool_name='edit_file' AND date(called_at) BETWEEN ? AND ? ORDER BY id", (first, last)).fetchall() if re.search(SRC, js(r[2]).get('path') or '')]
    byout = Counter(); callsout = Counter(); samepath = 0; total = 0
    for rid, sid, inp, outcome, fam in rows:
        key = fam if (fam and outcome != 'success') else outcome
        callsout[key] += 1
        p = js(inp).get('path')
        for t, ni in con.execute("SELECT tool_name, input_json FROM tool_calls WHERE session_id=? AND id>? ORDER BY id LIMIT 3", (sid, rid)).fetchall():
            if t in ("edit_file", "edit_code"): break
            if t == "run_command":
                c = js(ni).get("command") or ""
                if STRICT.search(c):
                    byout[key] += 1; total += 1
                    if p and p in c: samepath += 1
                    break
    print(f"{first}..{last}: edit_file(src) {len(rows)}; strict shell source rewrites within 3 calls: {total} ({100*total/len(rows):.1f}%); naming the same path: {samepath}")
    for k, v in byout.most_common(): print(f"   after edit_file outcome {k}: {v} of {callsout[k]} ({100*v/callsout[k]:.1f}%)")
run("2026-11-10", "2026-11-26")
run("2026-11-28", "2026-12-11")
