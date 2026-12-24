---
kind: entry
status: dropped
title: What each doc action costs in the MCP tool surface, per action and for sets of actions
closed: 2026-12-24
created: 2026-11-18
entry_kind: experiment
log:
- '2026-11-18 exploring created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-12-24 exploring -> dropped codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-12-24
when: now
---

**Question:** if an action of `doc` leaves the MCP tool list (project 2), how many characters of the tool surface does it free, and which actions are cheap to remove?

**Rests on:** [[2026-11-18-usage-doc-actions-through-mcp-and-codescout-py-runs-14-days]] (calls per action, this machine, 14 days to 2026-11-18).

**Instrument:** the JSON schema of `doc`, taken with `codescout call doc --schema`, and the `Args` struct of each of the 18 handlers in `src/librarian/tools/`. A wire parameter counts as "read only by action A" when A is the only handler whose `Args` has that field. The two objects that the dispatcher flattens before the handler sees them are mapped by hand from `flatten_event_args` and `flatten_augment_args` (`src/librarian/tools/artifact.rs`): `event` goes to `event_create`; `augment` goes to `augment` and to `create` (`create::Args` has an `augment` field). The unit is the compact JSON length of `"name":{...},`, which is what `tool_surface_report_lengths` counts.

**Unit check (run, not assumed):** the schema of `doc` with the injected `workspace` parameter (`CodeScoutServer::inject_workspace_param`) has 18119 characters by this method. The test `tool_surface_report_lengths` prints 18119 for `doc`. The difference is 0.

**Baseline at 43b818729 (`src/` clean):** the whole surface is 57444 characters (descriptions 7004, schemas 49683, annotations 757) for a budget of 57574, so the headroom is 130. `doc` is 19601 of it (description 1482, schema 18119). `librarian` is 10178. Run: `scripts/with-slot.sh cargo test --lib tool_surface_report_lengths -- --nocapture`.

**Result.** Characters freed when only this action leaves (own parameters plus its entry in the `action` enum):

| action | calls, 14 days | parameters read only by it | freed |
|---|---:|---|---:|
| append_entry | 219 | id_prefix, entry, cites, anchor_heading, index_row, index_after_line | 2055 |
| event_create | 39 | event | 1603 |
| get | 1626 | include_links, links_direction, links_rel, include_observations, full, heading, occurrence, headings, entry_filter, start_line, end_line | 1409 |
| update | 2514 | patch, commit_refresh | 1376 |
| find | 584 | filter, semantic, augmented, include_archived, offset | 1317 |
| update_entry | 8 | entry_id, fields | 827 |
| move | 143 | new_rel_path | 562 |
| graft | 0 | from_id, into_id | 401 |
| rekey_prefix | 0 | from, to | 385 |
| create | 722 | collection, repo | 369 |
| event_list | 3 | kinds, since, until | 333 |
| graph | 1 | depth, rels, include_events | 327 |
| augment | 3 | merge | 302 |
| link | 1 | src_id, dst_id, rel | 234 |
| state_at | 0 | commit, timestamp | 212 |
| list_stale | 1 | threshold_hours | 148 |
| gather | 0 | none | 9 |
| delete | 258 | none | 9 |

Rows do not add up when two actions share a parameter: `entry` and `entry_collection` are read by `append_entry` and `update_entry`; the `augment` object (2418 characters, the largest parameter) is read by `augment` and by `create`, so it stays while `create` stays. These sets are computed together:

| actions that leave | count | freed | share of the 57444 surface |
|---|---:|---:|---:|
| calls <= 3 in 14 days (graft, state_at, rekey_prefix, gather, link, graph, list_stale, event_list, augment) | 9 | 2351 | 4.1% |
| the same, plus update_entry and event_create (calls <= 39) | 11 | 4781 | 8.3% |
| the same, plus append_entry and move | 13 | 7901 | 13.8% |
| all 18 actions (the whole tool: 19601 with its description) | 18 | 17789 | 31.0% |

**What this says:** the nine actions with at most 3 calls free 2351 characters, 18 times the present headroom of 130. The expensive single parameters belong to actions that are used: `event_create` (`event`, 1603) has 39 calls in 14 days, `append_entry` has 219. Taking the whole tool out frees 19601, but the seven actions with the most calls had 6066 of the 6130 calls through MCP, and `codescout py` had 61 runs.

**What the instrument cannot see:**

- Usage is this machine only. An action with 1 call here can be the main action of another user.
- It counts calls, not need: `rekey_prefix` and `graft` have 0 calls, and they are the actions that rename an id prefix and fold one row's history into another. How often a ledger needs that, and what it costs to do it by another path, is not measured.
- The 8 `doc` calls with `action` `read` are in no row: `read` is not in the `action` enum.
- It counts parameters only. The 1482 characters of the `doc` description and the sentences in the remaining parameters that name a removed action (for example `find/list_stale` in `scope`) would also shrink. Not measured, so the freed numbers are a floor.
- `refuse_dry_run`, `resolve_doc_refs` and `write_target_id` in `artifact.rs` also read `id`, `src_id` and `dst_id`. They were not read to the end, so those three are assumed to follow the handler map.
- No removal was run. The unit is checked against the test; the effect of an edited schema on the test is not.
- The schema came from the release binary built on 2026-11-18 10:13, not from a build of `43b818729`. The two agree to the character (see the unit check), so no schema change is hidden between them.

**Addendum, same day: sessions per action.** Read-only query on `tool_calls` of `.codescout/usage.db`, window from 2026-11-04 18:54:03. The database has grown since the measurement entry, so `doc` shows 6142 calls from 132 sessions. Six sessions made 4409 of those calls (71.8%), so a count of calls follows those six sessions. Sessions that called each action, for all sessions and then without the six most active:

| action | sessions | without the top six |
|---|---:|---:|
| get | 100 | 94 |
| find | 81 | 75 |
| update | 71 | 65 |
| create | 49 | 43 |
| append_entry | 29 | 23 |
| move | 23 | 21 |
| delete | 4 | 3 |
| event_create | 4 | 2 |
| update_entry | 2 | 1 |
| event_list, augment, list_stale, link, graph | 1 each | 1, 0, 0, 0, 0 |
| graft, state_at, rekey_prefix, gather | 0 | 0 |

`delete` is the row where calls mislead: 258 calls came from 4 sessions, and the 3 sessions outside the top six made 7 calls. The `read` calls are 8 calls from 3 sessions. The top six are a proxy for the builder sessions, not a list of them: [[2026-11-18-measure-the-project-2-baseline-without-the-builder-sessions]] plans the measure that removes the builders properly. The numbers in the first table of this entry (calls) stay as measured.

**Correction, same day: the unit of the addendum is the session id, not the session.** `cc_session_id` holds `<session>` for a main session and `<session>/<agent>` for a subagent. In the window, 833 ids are 97 root sessions (740 ids carry the suffix). The `doc` calls come from 132 ids, which are 52 root sessions, and the six most active root sessions made 4654 of 6145 calls (75.7%). Root sessions that called each action (all, then without the top six): get 44 (38), find 42 (36), update 42 (36), create 39 (33), append_entry 24 (18), move 15 (12), delete 4 (3), event_create 4 (2), update_entry 2 (1), event_list 1 (1), augment 1 (0), list_stale 1 (0), link 1 (0), graph 1 (0), read 3 (2). The rare actions have the same counts as in the addendum table, so rule item 1 and sets A and B do not change. The four common actions are used by 39 to 44 of the 52 root sessions (75% to 85%): taking them out changes the habit of almost every session that uses `doc`. The measurement entry [[2026-11-18-usage-doc-actions-through-mcp-and-codescout-py-runs-14-days]] has the same defect in its session counts (see the finding in `residuals`).

**Script** (stdin: none; args: the schema file and a JSON map of calls per action; it reads the handler sources and prints the two tables):

```python
"""Doc schema cost per action: which wire params only one action reads, and what leaving MCP frees."""
import json, re, sys
from pathlib import Path
root = Path('/home/marius/work/claude/codescout/src/librarian/tools')
schema = json.load(open(sys.argv[1]))
props = schema['properties']
acts = props['action']['enum']
files = {'find':'find.rs','get':'get.rs','create':'create.rs','update':'update.rs','move':'mv.rs','delete':'delete.rs',
 'graft':'graft.rs','link':'link.rs','graph':'graph.rs','state_at':'state_at.rs','append_entry':'append_entry.rs',
 'update_entry':'update_entry.rs','rekey_prefix':'rekey_prefix.rs','event_create':'event_create.rs',
 'event_list':'timeline.rs','augment':'augment.rs','gather':'refresh.rs','list_stale':'refresh_stale.rs'}
def args_fields(t):
    t = t.split('#[cfg(test)]')[0]
    m = re.search(r'struct Args\s*\{', t); i = m.end(); d = 1
    while d: d += (t[i]=='{') - (t[i]=='}'); i += 1
    body = t[m.end():i-1]; out=[]; pend=''
    for line in body.splitlines():
        s=line.strip()
        if s.startswith('#['): pend+=s; continue
        f=re.match(r'(?:pub(?:\([a-z]+\))? )?(\w+)\s*:', s)
        if f:
            out.append(f.group(1)); out += re.findall(r'alias\s*=\s*"(\w+)"',pend); pend=''
    return out
reads = {a: set(args_fields((root/f).read_text())) for a,f in files.items()}
# wire names that differ from Args fields (artifact.rs flatten_event_args / flatten_augment_args / id_as_artifact_id)
reads['event_create'] = {'id','event'}                       # Args fields arrive nested inside `event`
reads['augment'] = {'id','merge','augment'}                  # Args fields arrive nested inside `augment`
reads['event_list'] = (reads['event_list'] - {'artifact_id'}) | {'id'}
reads['state_at'] = (reads['state_at'] - {'artifact_id'}) | {'id'}
reads['link'] |= set(); 
def cost(k): return len(json.dumps(k, ensure_ascii=False)) + 1 + len(json.dumps(props[k],separators=(',',':'),ensure_ascii=False)) + 1
consumers = {k: sorted(a for a,r in reads.items() if k in r) for k in props if k!='action'}
orphan = [k for k,c in consumers.items() if not c]
total = sum(cost(k) for k in props)
enum_cost = {a: len(json.dumps(a))+1 for a in acts}
calls = json.loads(sys.argv[2])
print(f'schema properties {len(props)}; summed property cost {total} chars (compact JSON)')
print('read by no action (kept in every scenario):', orphan)
print()
print(f'{"action":14}{"calls14d":>9}{"own params":>11}{"chars":>7}{"+enum":>6}{"=freed":>7}  params read only by this action')
for a in sorted(acts, key=lambda a: calls.get(a,0)):
    own = [k for k,c in consumers.items() if c==[a]]
    ch = sum(cost(k) for k in own)
    print(f'{a:14}{calls.get(a,0):>9}{len(own):>11}{ch:>7}{enum_cost[a]:>6}{ch+enum_cost[a]:>7}  {",".join(own) or "-"}')
def freed(S):
    gone = [k for k,c in consumers.items() if c and set(c) <= set(S)]
    return gone, sum(cost(k) for k in gone) + sum(enum_cost[a] for a in S)
print()
for name, S in [('rare-A: calls<=3 in 14d', [a for a in acts if calls.get(a,0)<=3]),
                ('rare-B: calls<=39 (adds event_create)', [a for a in acts if calls.get(a,0)<=39]),
                ('rare-C: B + update_entry/append_entry/move', [a for a in acts if calls.get(a,0)<=39]+['append_entry','move']),
                ('all 18', acts)]:
    g, n = freed(S)
    print(f'{name}: {len(S)} actions leave -> frees {n} chars; params gone: {",".join(g)}')
```

Run: `codescout call doc --schema > /tmp/doc-schema.json`, then `python3 -I savings.py /tmp/doc-schema.json '{"update":2514,"get":1626,"create":722,"find":584,"delete":258,"append_entry":219,"move":143,"event_create":39,"update_entry":8,"augment":3,"event_list":3,"graph":1,"link":1,"list_stale":1}'`.

## Closed

Obsolete: per-action MCP schema subtraction for partial `doc` hiding is moot after `83e5e114a` removed the entire `doc` tool from MCP and deleted `src/librarian/advertised.rs` (`DOC_HIDDEN`; [[2026-12-20-doc-and-librarian-are-door-only-in-every-project-the-staged]]).
