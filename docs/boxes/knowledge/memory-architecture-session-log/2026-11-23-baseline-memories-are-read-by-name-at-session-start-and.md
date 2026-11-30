---
kind: entry
status: open
title: 'Baseline: memories are read by name at session start and almost never at the edit they are about'
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
---

## F-3 — Baseline: memories are read by name at session start and almost never at the edit they are about

**Observed:** The use of memories in `.codescout/usage.db`, window 2026-10-24 to 2026-11-23 (the whole retained table, 208,465 rows). This is the baseline that the steps of the memory-architecture proposal in the `adr` box are measured against.

| Measure | Value |
|---|---|
| `memory` reads | 815; 804 name a topic, **13 carry a `query`** (1.6%) |
| Reads with `sections` | 79 (average output 1,294 B); without: 736 (average 2,873 B, max 9,631 B) |
| Main sessions (cc_session_id, no agent_id, at least 20 calls) with at least one memory read | 74 of 116 (63.8%), 5.82 reads on average |
| **Subagents** (agent_id set, at least 20 calls) with at least one memory read | **59 of 666 (8.9%)**, 0.2 reads on average |
| (session, agent) pairs that edit a file that a topic anchors | 164; 38 of them read at least one anchoring topic (23%) |
| (pair, anchoring topic) combinations | 1,061; **the topic was read in 100 (9.4%)** |
| Most-missed anchoring topics | `research/python-script-runner-state-20261117` 71, `project-overview` 68, `architecture` 66, `system-prompt` 56, `research/rust-toolchain-upgrade-20261105` 54, `conventions` 52, `domain-glossary` 46, `gotchas` 44 |
| Topics never read in the window | 11 of 80, most of them `research/setup-ab-*` |

**Limits of these numbers:**
- A topic anchor covers the whole topic (`.anchors.toml`), so "a topic anchors this file" does not prove that the topic was relevant to the edit. The 9.4% is a lower bound on real use and an upper bound on the misses.
- A subagent can receive memory text in its brief; `usage.db` cannot see that.
- 456 `memory` rows have no `input_json`, so the counts by action are lower bounds.
- An edit is a call of `edit_code`, `edit_file` or `create_file` whose `path` equals an anchor path exactly.

**Queries (sqlite3 on `.codescout/usage.db`):**

```sql
-- sessions with a memory read, main vs subagent
with s as (select cc_session_id sid, agent_id is not null sub, count(*) n,
  sum(tool_name='memory' and json_extract(input_json,'$.action')='read') mr
  from tool_calls where cc_session_id is not null group by cc_session_id, agent_id is not null having n>=20)
select sub, count(*), sum(mr>0), round(100.0*sum(mr>0)/count(*),1), round(avg(mr),2) from s group by sub;
-- reads by query, and sectioned vs whole
select count(*), sum(json_extract(input_json,'$.query') is not null) from tool_calls
 where tool_name='memory' and json_extract(input_json,'$.action')='read';
```

**Anchor join (run with `python3 -I <script> <repo root>`):**

```python
import sqlite3, json, sys, tomllib, pathlib, collections
root = pathlib.Path(sys.argv[1]); mem = root/".codescout/memories"
anch = collections.defaultdict(set)
for f in mem.rglob("*.anchors.toml"):
    if ".history" in f.parts: continue
    topic = str(f.relative_to(mem))[:-len(".anchors.toml")]
    try: d = tomllib.loads(f.read_text())
    except Exception: continue
    for a in d.get("anchors", []): anch[a["path"]].add(topic)
db = sqlite3.connect(root/".codescout/usage.db")
rows = db.execute("select cc_session_id, agent_id, tool_name, input_json from tool_calls where cc_session_id is not null and tool_name in ('edit_code','edit_file','create_file','memory')").fetchall()
reads = collections.defaultdict(set); edits = collections.defaultdict(set)
for sid, aid, tool, inp in rows:
    try: j = json.loads(inp or "{}")
    except Exception: continue
    if tool == "memory":
        t = j.get("topic")
        if t: reads[(sid, aid)].add(t.split("/")[0] if t.startswith("research/effort") else t)
    else:
        p = j.get("path") or j.get("file_path")
        if p and p in anch: edits[(sid, aid)].add(p)
tot = hit = 0; miss = collections.Counter(); any_read = 0
for key, paths in edits.items():
    topics = set().union(*(anch[p] for p in paths)); r = reads.get(key, set())
    any_read += bool(topics & r)
    for t in topics:
        tot += 1; hit += t in r
        if t not in r: miss[t] += 1
print(len(edits), any_read, tot, hit, miss.most_common(8))
```

**Valid:** dated 2026-11-23

**Index row:** | F-3 | 2026-11-23 | high | measurement | open | **Baseline: memories are read by name at session start and almost never at the edit they are about** |
