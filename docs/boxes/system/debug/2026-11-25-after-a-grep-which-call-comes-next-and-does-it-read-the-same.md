---
kind: entry
status: current
title: After a grep, which call comes next, and does it read the same file? From usage.db
blind_spot: the next call is not always a recovery; the parser found no matched file for 52% of declaration greps (reason not examined), so the same-file counts are a floor; the declaration filter is a pattern-prefix guess; one project database only
created: 2026-11-25
entry_kind: recipe
log:
- '2026-11-25 current created codescout:a5f8cd5e-dfe7-4626-ba3f-9266eec239a6'
needs: .codescout/usage.db with cc_session_id filled, sqlite3 and python3; seconds on 26k grep rows
question: After a grep, which tool does the agent call next, and is a following read_file on a file the grep matched?
run: the sqlite3 block, then python3 -I samefile.py, both from the repository root
status_since: 2026-11-25
verified_at: 2026-11-26, this checkout, window 2026-11-05 to 2026-11-26 UTC
---

Run both from the repository root. The SQL gives the next call after a `grep`, split into declaration-shaped patterns and the rest. The script checks whether the next `read_file` reads a file the `grep` matched.

Next call after a `grep` (same session and same agent, ordered by `id`):

```sh
sqlite3 -header -column .codescout/usage.db <<'SQL'
with c as (
  select id, tool_name t, json_extract(input_json,'$.pattern') pat,
         lead(tool_name) over w nxt
  from tool_calls
  where called_at > datetime('now','-21 day') and cc_session_id is not null
  window w as (partition by cc_session_id, coalesce(agent_id,'') order by id)
), g as (
  select case when pat like 'fn %' or pat like 'pub fn %' or pat like 'pub(crate) fn %' or pat like 'async fn %' or pat like 'pub async fn %'
              or pat like 'struct %' or pat like 'pub struct %' or pat like 'enum %' or pat like 'pub enum %' or pat like 'trait %' or pat like 'pub trait %'
              or pat like 'impl %' or pat like 'const %' or pat like 'mod %' or pat like 'type %' then 'decl' else 'other' end kind, nxt
  from c where t='grep'
)
select kind, coalesce(nxt,'(none)') next_tool, count(*) n,
       round(100.0*count(*)/sum(count(*)) over (partition by kind),1) pct
from g group by kind, nxt having n >= 40 order by kind, n desc;
SQL
```

Does the next `read_file` read a file the `grep` matched? Save as `samefile.py`, run `python3 -I samefile.py`:

```python
import json, re, sqlite3, collections

DB = "file:.codescout/usage.db?mode=ro"  # run from the repository root
con = sqlite3.connect(DB, uri=True)
rows = con.execute(
    """select id, cc_session_id, coalesce(agent_id,''), tool_name, input_json, output_json
       from tool_calls
       where called_at > datetime('now','-21 day') and cc_session_id is not null
       order by cc_session_id, coalesce(agent_id,''), id"""
).fetchall()

DECL = re.compile(r"^(pub(\([a-z]+\))? )?(async )?(fn|struct|enum|trait|impl|const|mod|type) ")
HDR = re.compile(r"^  (\S+) \(\d+\)\s*$", re.M)


def jl(s):
    try:
        return json.loads(s) if s else {}
    except Exception:
        return {}


def matched_files(out):
    data = jl(out)
    text = ""
    if isinstance(data, list):
        text = "".join(p.get("text", "") for p in data if isinstance(p, dict))
    return set(HDR.findall(text))


def norm(p):
    p = (p or "").lstrip("./")
    return p


stats = collections.defaultdict(collections.Counter)
prev_key = None
for i, (rid, sid, aid, tool, inp, out) in enumerate(rows):
    if tool != "grep":
        continue
    g = jl(inp)
    pat = g.get("pattern") or ""
    kind = "decl" if DECL.match(pat) else "other"
    ctx = int(g.get("context_lines") or 0)
    files = {norm(f) for f in matched_files(out)}
    # next call in the same session + agent
    nxt = rows[i + 1] if i + 1 < len(rows) and rows[i + 1][1] == sid and rows[i + 1][2] == aid else None
    c = stats[kind]
    c["n"] += 1
    if not files:
        c["no_match_files_parsed"] += 1
    c["ctx>=5" if ctx >= 5 else "ctx<5"] += 1
    if nxt is None:
        c["next:none"] += 1
        continue
    if nxt[3] != "read_file":
        c["next:other_tool"] += 1
        continue
    p = jl(nxt[4]).get("path") or ""
    if p.startswith("@"):
        c["next:read_file_buffer"] += 1
    elif norm(p) in files:
        c["next:read_file_SAME_file"] += 1
        c[("same|ctx>=5" if ctx >= 5 else "same|ctx<5")] += 1
    elif files:
        c["next:read_file_other_file"] += 1
    else:
        c["next:read_file_unknown(no files parsed)"] += 1

for kind in ("decl", "other"):
    print("==", kind)
    for k, v in sorted(stats[kind].items(), key=lambda kv: -kv[1]):
        print(f"  {v:6d}  {k}")
```

Result on 2026-11-26, window 2026-11-05 to 2026-11-26 UTC: after a declaration-shaped `grep` the next call is `read_file` 30.2% of the time, after any other `grep` 22.7%. Among the `read_file` calls whose file could be resolved, the same file as the `grep` match is 56% after both kinds, so the chain is not specific to declarations. Source: the 2026-11-26 session that measured `semantic_search` use; the finding is in [[2026-11-10-semantic-search-is-almost-unused]].

Pitfall met on the way: a CTE (`with ... as`) lives for one statement only. Two `select`s that both read `g` need the `with` clause twice, or the second fails with `no such table: g`.
