"""CAP-20 sizing: how many create_file calls retype content a prior call in the
same session already showed (proxy: a long distinctive line of the content occurs
in an earlier output_json of that session)."""
import json, os, sqlite3, sys, collections

# usage: cap20-count.py <usage.db> [loose]
# strict (default): at least 2 of 3 probe lines must occur in an earlier output;
# loose: 1 of 3 (an upper bound; it also counts a new file written after a similar one).
LOOSE = len(sys.argv) > 2 and sys.argv[2] == "loose"
DAYS = int(os.environ.get('DAYS', '0'))  # 0 = the whole db; DAYS=7 = the 7 days before the newest row
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
rows = db.execute(
    "select id, cc_session_id, called_at, tool_name, input_json, output_json, client_name "
    "from tool_calls where cc_session_id is not null and cc_session_id != '' " + (f"and called_at >= datetime((select max(called_at) from tool_calls), '-{DAYS} days') " if DAYS else "") + "order by cc_session_id, id"
).fetchall()

by_sess = collections.defaultdict(list)
for r in rows:
    by_sess[r[1]].append(r)

def probes(content):
    lines = [l.strip() for l in content.split("\n")]
    cand = [l for l in lines if 50 <= len(l) <= 200 and sum(c.isalnum() for c in l) > 30]
    cand.sort(key=len, reverse=True)
    # up to 3 distinctive lines spread over the file
    step = max(1, len(cand) // 3)
    return [json.dumps(c)[1:-1] for c in cand[::step][:3]]

tot = hit = 0
tot_b = hit_b = 0
src = collections.Counter()
for sid, calls in by_sess.items():
    seen = []  # (tool_name, output_json)
    for (id_, _s, at, tool, inp, out, client) in calls:
        if tool == "create_file" and inp:
            try:
                content = json.loads(inp).get("content") or ""
            except Exception:
                content = ""
            if len(content) >= 500:
                ps = probes(content)
                tot += 1
                tot_b += len(content)
                if ps:
                    found = None
                    for t, o in reversed(seen):
                        if o and sum(p in o for p in ps) >= (1 if LOOSE else max(1, len(ps) - 1)):
                            found = t
                            break
                    if found:
                        hit += 1
                        hit_b += len(content)
                        src[found] += 1
        if out:
            seen.append((tool, out))
print(f"create_file with content >= 500 chars: {tot}  ({tot_b} bytes)")
print(f"content already shown earlier in the session: {hit}  ({hit_b} bytes)")
print("where it was shown:", dict(src))
