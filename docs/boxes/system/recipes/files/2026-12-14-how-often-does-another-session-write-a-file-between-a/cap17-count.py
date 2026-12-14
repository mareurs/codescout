"""CAP-17 sizing: how often does another session write a file between one session's
last read of it and that session's own write?  Source: usage.db tool_calls."""
import json, os, sqlite3, sys, collections

DAYS = int(os.environ.get('DAYS', '0'))  # 0 = the whole db; DAYS=7 = the 7 days before the newest row
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
READS = {"read_file", "symbols", "grep", "references"}
WRITES = {"edit_file", "edit_code", "create_file"}
rows = db.execute(
    "select id, called_at, tool_name, cc_session_id, input_json, outcome from tool_calls "
    "where tool_name in ('read_file','edit_file','edit_code','create_file','symbols','references') "
    "and cc_session_id is not null and cc_session_id != '' " + (f"and called_at >= datetime((select max(called_at) from tool_calls), '-{DAYS} days') " if DAYS else "") + "order by called_at, id"
).fetchall()

def path_of(inp):
    try:
        return (json.loads(inp) or {}).get("path") or ""
    except Exception:
        return ""

reads = collections.defaultdict(list)   # (session, path) -> [called_at]
writes = collections.defaultdict(list)  # path -> [(called_at, session)]
all_writes = []
for id_, at, tool, sid, inp, outcome in rows:
    p = path_of(inp)
    if not p or p.endswith("/") or "*" in p:
        continue
    if tool in READS:
        reads[(sid, p)].append(at)
    elif tool in WRITES:
        try:
            d = json.loads(inp) or {}
        except Exception:
            d = {}
        kind = tool + ((':' + str(d.get('action'))) if tool == 'edit_code' else (':overwrite' if tool == 'create_file' and d.get('overwrite') else ''))
        all_writes.append((at, sid, p, kind, outcome))
        writes[p].append((at, sid))

n_writes = len(all_writes)
with_read = 0
conflict = 0
bykind = collections.Counter()
allkind = collections.Counter()
foreign = set()
examples = []
for at, sid, p, tool, outcome in all_writes:
    prior = [t for t in reads.get((sid, p), []) if t < at]
    own = [t for t, s in writes[p] if s == sid and t < at]
    if not prior:
        continue
    with_read += 1
    allkind[tool] += 1
    base = max(prior + own)   # the session knows the file as of its last read or own write
    others = [(t, s) for t, s in writes[p] if s != sid and base < t < at]
    if others:
        conflict += 1
        bykind[tool] += 1
        for t, s in others:
            foreign.add((sid, p, t))
        if len(examples) < 5:
            examples.append((p, base, others[0][0], at))
print(f"writes with a path: {n_writes}")
print(f"writes preceded by a read of the same path in the same session: {with_read}")
print(f"of those, another session wrote the path between the read and the write: {conflict} ({100*conflict/max(1,with_read):.2f}%)")
for e in examples:
    print("  e.g.", e)
print(f"distinct (session, path, foreign write) conflicts: {len(foreign)}")
print(f"distinct paths: {len({p for _, p, _ in foreign})}, distinct victim sessions: {len({s for s, _, _ in foreign})}")
print("conflicts by kind of the late write:")
for k, v in bykind.most_common():
    print(f"  {k:24} {v:4} of {allkind[k]:5} ({100*v/allkind[k]:.2f}%)")
