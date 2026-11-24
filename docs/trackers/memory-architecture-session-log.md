---
id: b16df8e5e53a7a60
kind: tracker
status: draft
title: Memory Architecture — Session Log
tags:
- architecture
- memory
- session-log
topic: memory-architecture
entry_prefix:
- F
- W
snapshot_anchor: '| ID | Date | Severity | Category | Status | Title |'
entry_high_water_F: 13
---

# Memory Architecture — Session Log

## Purpose

Frictions (F-N) and wins (W-N) of the work stream that designs where memories live (per box, repo-wide, user-wide), how they are retrieved, and how they reach the prompt. Status vocabulary follows `docs/templates/session-log.md`. This is a prose ledger; the librarian allocates the ids.

## Index

| ID | Date | Severity | Category | Status | Title |
|----|------|---------:|----------|--------|-------|
| F-1 | 2026-11-23 | med | plan-drift | open | **Option C asked for a fifth status class; deferred + revisit_by already does it** |
| F-2 | 2026-11-23 | med | architectural | open | **The SessionStart name list has its own JS reader of the memory layout** |
| F-3 | 2026-11-23 | high | measurement | open | **Baseline: memories are read by name at session start and almost never at the edit they are about** |
| F-4 | 2026-11-23 | med | architectural | open | **No size cap, exact-title duplicate check only, and the bare name list sent three times** |
| F-5 | 2026-11-23 | high | plan-drift | open | **The worktree tracker asks a question that E6 ruling R7 already decided and E6a Task 5 already implements** |
| F-6 | 2026-11-23 | high | plan-drift | open | **The semantic index lacks entries filed since its last refresh; the meaning layer of the duplicate check is blind to same-day duplicates** |
| F-7 | 2026-11-23 | med | plan-drift | open | **B1 as planned would stay red: a test of decisions.rs imports the CLI, four more callers move, the test to move needs a CLI fixture** |
| F-8 | 2026-11-23 | low | plan-drift | fixed-verified | **B2 as planned names a loader that does not exist, lists two tests short and misses a third Declared constructor** |
| F-9 | 2026-11-23 | med | plan-drift | fixed-verified | **B3 as planned would break four callers of file_entry and leave the children of a split uncommitted on the CLI route** |
| F-10 | 2026-11-23 | high | measurement | open | **S1 ran: the pass rule holds, but 20 of the 44 missed pairs reach no entry, and the plan was wrong in four places** |
| F-11 | 2026-11-23 | med | plan-drift | fixed-verified | **B6 as planned compares paths and thresholds a meaning layer that is blind to today's entries: built as a target check plus a words hint** |
| F-12 | 2026-11-23 | med | measurement | open | **Task A3 measured: title words and title embeddings do not separate duplicates from neighbours; the first 200 characters of the body help** |
| F-13 | 2026-11-24 | high | measurement | open | **S2 replayed before the build: delivery at the path reaches 8.7% of (session, agent) pairs, the pass rule cannot fail, and reach is the open question** |

## Wins Index

| ID | Date | Impact | Pattern | Counterfactual | Status |
|----|------|-------:|---------|----------------|--------|

## F-1 — Option C asked for a fifth status class; the hot view already keeps a deferred entry out until its revisit_by is due

**Valid:** dated 2026-11-23

**Observed:** The option C synthesis of this session said that reference knowledge in a box (research findings, the procedures of the `debug` box) needs a new status class that is neither hot nor terminal. The code already has one. `StatusClass` has exactly four classes (`src/librarian/lifecycle/schema.rs:17-22`). `hot_view` (`src/librarian/lifecycle/hot_view.rs:120-215`) lists a `Blocked` or `Deferred` entry only when its `revisit_by` is due or when it is a suspect decision. A deferred entry that is not due stays out of the hot view and is not terminal.

**Plan said:** add a status class `reference` to `StatusClass` and teach `hot_view` to skip it.

**Reality:** declare a status word of class `deferred` (for example `reference: deferred`) and give each entry a `revisit_by` date. The entry is not hot until that date, and on that date it comes back as revisit-due. So the review date is also the staleness review of the knowledge, with no new code.

**Evidence:** The `debug` box readme (`docs/trackers/ledgers/debug/readme.md`) declares `current: open`, `stale: open` and `stale_after: 60d`, so its reference recipes are hot by design (15 hot in the `codescout box` view of 2026-11-23).

**Cost avoided:** a fifth `StatusClass` variant touches every `match` on `StatusClass` and the schema parser. The deferred form needs only readme changes.

**Limit:** a `deferred` entry with no `revisit_by` counts as `unclassified` in `hot_view` (same function), so every reference entry must carry the date. `StatusClass::needs_revisit` already requires it for `Blocked` and `Deferred`.

## F-2 — The SessionStart name list has its own JS reader of the memory layout, so a described index cannot be added in Rust alone

**Valid:** dated 2026-11-23

**Observed:** The option C synthesis proposed to push the list of memory names once, with one description line per topic, and to drop the other two copies. The list in the SessionStart hook does not come from the server. `hooks/detect.mjs` (about lines 172-212, in `../claude-plugins/codescout-companion`) walks `.codescout/memories/` in JavaScript and builds `CS_MEMORY_NAMES` itself. Its comment says that it copies the rules of `MemoryStore::list` (walkdir, path keys, `/` separators). The same list feeds the subagent block (`hooks/subagent-guidance.mjs`), which replaces the `memory(action="list")` call.

**Plan said:** add the description line in the server, and the index improves everywhere.

**Reality:** there are two readers of one layout, one in Rust and one in JavaScript. A description line added only in Rust leaves the hook and every subagent on bare names. A description parser added in JavaScript makes a second parser of the topic format, which is the drift that the 2026-11-15 design note rejected for the hot view (`/home/marius/work/claude/plugins/notes/2026-11-15-memory-system-for-ledgers-design-note.md`, § Consequences found after the decisions, decision 4).

**Consequence for the design:** the described index needs one renderer in the binary (a CLI command, like `codescout hot-view`), and the hook calls it. This is the same shape as the hot view (`hooks/hot-view.mjs:56` spawns `codescout hot-view <key> --project <root>`).

**Second finding, same scout:** `extract_title` (`src/tools/memory/mod.rs:105-119`) takes the first sentence up to 80 characters. It serves the legacy `remember` records, not topic files. A topic description has no existing source, so the design must choose one (the `# title` line, or a declared first line).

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

## F-4 — The write path has no size cap and an exact-title duplicate check only, and the delivery path sends the bare name list three times

**Observed (2026-11-23):** the facts that the three write rules and the delivery steps of the memory-architecture proposal (`adr` box) rest on.

**Size:**
- No size cap exists for a memory topic or for a box entry. The only size constant under `src/memory` and `src/tools/memory` is `MAX_HASHED_FILE_BYTES` (`src/memory/hash.rs:17`), which is about anchor hashing. A topic write has a shrink guard only (`shrink_guard_error`, `src/tools/memory/mod.rs:181`).
- Topics: 80 live (`.codescout/memories`, `.history/` excluded), 672,938 B; 41 over 4 KB, 26 over 8 KB, 9 over 16 KB. Largest: `eval-design` 71,533 B, `artifact-identity-state` 52,108 B, `gotchas` 40,957 B.
- Box entries: 340 live (`docs/trackers/{ledgers,streams}`, readmes and `archive/` excluded); median 2,722 B, p90 7,618 B, max 90,812 B; 96 over 4 KB.
- `INLINE_BYTE_BUDGET` is 9,000 B (guide `progressive-disclosure`), so an 8 KB entry fits in one inline read.

**Duplicates:**
- `file_entry` (`src/memory/intent/boxes.rs`, the one `add` of the CLI and MCP routes) refuses only a title that a live entry has after `normalise` (lowercase, punctuation removed, whitespace collapsed): `LiveDuplicate` (`boxes.rs:166`, check at `:212-223`). No check by meaning or by anchor exists.
- `find --meaning` works in one box only; the key-less form refuses it (`src/cli/boxes/mod.rs:649-653`).

**Stores and retrieval:**
- A topic has no frontmatter and no owner or box field. `SemanticMemory` holds `project_id`, `bucket`, `title`, `content`, `anchors`, `created_at`, `updated_at` (`src/retrieval/memory_payload.rs:33-40`); `cross_embed_memory` writes `bucket: "structured"` always (`src/tools/memory/mod.rs:363`). Private topics are never embedded (`mod.rs:1257`, `:1432`).
- `MemoryFilter.anchor_path` exists on both backends (`src/memory/semantic_store.rs:36-45`); no action of the `memory` tool uses it.
- Topic queries use `SemanticMemoryStore`; box queries use `doc(find, semantic=…)` in the librarian catalog (`box_query`, `boxes.rs:869-894`).

**Delivery:**
- At session start the full list of names arrives three times: the SessionStart hook (`codescout MEMORIES:`, built by the JS walk in `hooks/detect.mjs`, see F-2), the `memories` array of `workspace(activate)`, and the "Project Status (details)" block of the first tool response (`build_status_response_block`, `src/prompts/mod.rs:299`). About 7 KB each, about 14 KB duplicated. Each subagent gets another copy through `hooks/subagent-guidance.mjs`.
- No copy has a description line, so the model chooses from slugs.
- The hot view hook (`hooks/hot-view.mjs`, `MAX_COLLECTIONS = 8`) checks collections in alphabetical order, so `runtime` and `work-streams` fall off in this repository.
- Doc drift: `src/prompts/README.md` and the comments at `src/prompts/mod.rs:42-45` imply that the name list is in the server instructions; `persistent_status_segments` filters it out (`mod.rs:263-269`).

**Layering:** `file_entry` sits in `src/memory/intent/boxes.rs`, one end of the open cycle with `src/cli/boxes/read.rs` (residual `2026-11-22-the-box-domain-module-memory-intent-boxes-depends-on-the-cli`).

**Valid:** dated 2026-11-23

## F-5 — The worktree tracker asks a question that E6 ruling R7 already decided and E6a Task 5 already implements

**Valid:** dated 2026-11-23

**Observed:** `docs/trackers/temp/box-writes-from-a-linked-worktree.md` (commit `a508ae1d0`) lists options A to D for box writes from a linked worktree and asks an exploring session to choose. It cites none of these, which already hold the answer:

- `docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md`, operator rulings R3 (a linked worktree resolves in its own checkout and forks nothing) and R7 (box writes in a worktree: the refusal is lifted for unbatched boxes on both routes when the write gate is open; a batched box keeps the refusal; an unbatched `commit: new-entries` add commits on the worktree's branch).
- Commit `5c91e69a2` (2026-11-23 14:28, branch `feat/e6a-derived-writes-20261123`, worktree `.worktrees/e6a-derived-writes-20261123`), "box writes from a linked worktree on an opted-in checkout resolve in the worktree; batched boxes keep the refusal (E6a Task 5)". Read: `refuse_box_write_in_a_worktree` now returns `Ok` when `boxes::box_write_runs_in_a_worktree(doc.derived_writes_open(ctx), root, key)`; `box_root` returns the worktree root when the gate is open.
- Spec `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` § Worktrees and machines: the overlay (shadow rows, fork events, `merge_worktree`) is removed in E7.

R7 is option B of the tracker, with option D's split reduced to one existing key: `commit: batched` keeps the refusal.

**Gate facts for this repository (read):** the gate is `derived_writes_open` = `derived_checkout(ctx)` (production `ctx.derived` is `DerivedSource::Checkout`, `src/librarian/mod.rs:605` on the E6a branch) and `guard::opted_in(git_root)`, which needs the line `/.codescout/derived.db*` in the `.gitignore` committed at HEAD, and `CODESCOUT_DERIVED_WRITES` not `0`. `experiments` has that line (`.gitignore:89`), so this repository is opted in. Boxes with `commit: batched` today: `frictions`, `residuals`. All other boxes are `commit: new-entries`.

**Second drift (low):** `docs/research/2026-11-22-artifact-identity-e5-e8-rescout.md` § E7 says "No such refusal is in code on either tree". Commit `724226548` (2026-11-19) added it, and `git branch --contains` lists both `experiments` and `integration/identity-e4-e8-20261117`.

**Cost if missed:** an exploring session would design and maybe implement A, C or D on `experiments` while E6a changes the same functions (`refuse_box_write_in_a_worktree`, `box_root`, the CLI refusal sites) on the integration line: duplicated work and a merge conflict on a seam that is already decided.

**Remedy:** the tracker's open questions narrow to what R7 leaves: (1) whether the proposal's `laws` box may be `commit: new-entries` (then it works from a worktree after E6a) or needs `batched` (then it stays refused); (2) whether "a law is in force only after its branch merges" is acceptable, which is the meaning R7 gives; (3) when E6a reaches `experiments`, since S3 to S5 need it.

## F-6 — The doc semantic index lacks the entries filed since its last refresh, so a duplicate check by meaning cannot see the likeliest duplicates

**Observed (2026-11-23, main checkout `experiments`, old catalog):** `doc(find, semantic=…)` ranks a box entry dated 2026-11-22 by its own title and does not rank one dated 2026-11-23. The nearest hits for the exact title of the proposal filed that morning (`docs/trackers/ledgers/adr/2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a.md`) are unrelated documents at distance about 0.44.

**Plan said:** layer 3 of the duplicate check (S1.5, plan Task B6) asks `live_entries(door, &bx, Some((title, 3)))` and refuses an entry whose `distance` is at or below a calibrated threshold (`DUPLICATE_MAX_DISTANCE`, plan Task A3).

**Reality:** the search only ranks what the index embedded at its last refresh. A duplicate of an entry filed in the same session, or on the same day by a peer session, is the likeliest duplicate, and it is the one the search cannot see.

**Probes (run from the repository root; single-quoted JSON, as the door requires):**
- `codescout box adr find --meaning "a dead artifact id citation is refused at commit time" --json` returns `hits: []` and the scope line "none of the 25 entries of the folder ranked, and an entry the index has not embedded is never ranked". All 25 entries of the `adr` box were filed on 2026-11-22 or 2026-11-23.
- `codescout call doc '{"action":"find","semantic":"memory","filter":{"rel_path":{"contains":"docs/trackers/ledgers/"}},"limit":3}'` ranks three bug entries dated 2026-11-21 and 2026-11-22. The same call with `gate` and `worktree` ranks entries dated 2026-11-22.
- Own-title test in `docs/trackers/ledgers/bugs/`: the bug "memory action delete answers ok for a topic only the project holds" (2026-11-22) is in its own page of 5; the bug "a lock kept by a child of a dead owner is named as such" (2026-11-23; 9 bugs of that date exist) is not.
- The same title query with no folder filter ranks documents under `docs/issues/` and `docs/superpowers/` and no entry of the day.

**Not established:** why the index is behind (no reindex since 2026-11-22, or `doc(create)` does not embed the new entry; E6 plan R11 says the old indexer runs only on an explicit `reindex`), and whether a reindex fixes it. I did not run a reindex: it writes the catalog and the vector store that other sessions use. The check covers the old catalog on `experiments`; E6a's derived index is another code path (`find.rs` +422 lines on that branch) and was not tested.

**Consequence for the design:** a duplicate check that depends on the index fails open for fresh entries, in the very case that matters. The check should read what `open_box` already reads: every live entry's title and body from the folder, in the same process, with no embedder and no index.

**Proposed change (not applied; the operator decides):** replace layer 3 "by meaning" with "by words": the normalised title tokens of the new entry against those of each live entry, as a token overlap (Jaccard) over the title, with a threshold fixed on the pairs of the 340 live entries by reading the folders offline (plan Task A3, with no index). Keep the anchor layer. The semantic layer can come back as an addition when the index is shown to be fresh. This follows the repository's Iron Law for agents: one model, one method per job, no extra call, no dependency on a running embedder.

**Valid:** dated 2026-11-23

## F-7 — B1 as planned would stay red: a test of decisions.rs imports the CLI, four more callers move, and the test to move needs a CLI fixture

**Valid:** dated 2026-11-23

**Observed:** Scout of B1 on `experiments` at 30075a045, after E6a Task 5 (5c91e69a2) reached it. The three call sites in `src/memory/intent/boxes.rs` (482, 517, 1023) and the four items in `src/cli/boxes/read.rs` (`Row`, `rows`, `unparsed_only`, `unread_json`) are where the plan says. Three differences from the plan:

1. The guard test `memory_intent_imports_nothing_from_the_cli` bans `crate::cli::` in every file under `src/memory/`. `src/memory/intent/decisions.rs:762`, inside its `mod tests`, imports `crate::cli::boxes::door::LibrarianDoor`. The guard would stay red after the move.
2. The plan names `read.rs` and `boxes.rs` as the only files to repoint. `Row` and `rows` are also used in `src/cli/boxes/write/rewrite.rs:13`, `unparsed_only` in `src/cli/boxes/write.rs:1413` and `1439`, and `unread_json` in `src/cli/boxes/check.rs:27`.
3. The test `rows_run_newest_created_first_and_key_breaks_a_tie` uses `Repo` from `cli::boxes::tests`. A moved test would import the CLI again.

**Resolution:** The guard scans non-test code only: the text before `#[cfg(test)]` + `mod tests`, and no file named `*tests.rs`. `read.rs` re-exports the four items with `pub(crate) use`, so the other callers keep their paths and the plan stays one definition per item. The moved test is rebuilt on a tempdir, as `root.rs` `ledger` does.

## F-8 — B2 as planned names a loader that does not exist, lists two tests short and misses a third Declared constructor

**Valid:** dated 2026-11-23

**Observed:** Scout and build of B2 on `experiments` at b6a756136. Four differences from the plan:

1. The plan says to load the schema of the entry's collection "with the loader `places_as_entry` already uses". `places_as_entry` (`src/librarian/tools/mod.rs`) only places a path with `layout::place`; it loads no schema. The B2 code reads the readme with `load_collection_dir_lenient(root, &place(rel).collection_dir)` in `ensure_box_anchors` (`src/librarian/tools/lifecycle_anchors.rs`). Both arms of `write_anchors` call it. The old arm now keeps the root that `root_and_rel_path` gives; the derived arm asks `root_and_rel_path` for it.
2. The plan lists the refusal text in `src/cli/boxes/write.rs` only. The text is also asserted in `tests/cli_box.rs` (`core_add_with_an_anchor_is_refused_for_a_kind_other_than_decision`) and, as a substring, in a `decisions.rs` test.
3. The plan prints the kinds as `(decision)`. The code prints them as `` (`decision`) ``, so the old assertions on `` `decision` `` hold.
4. `file_decision` reads `Declared` from `box_declarations`. A second constructor of `Declared` sits in `resolve_olds` (`src/memory/intent/decisions.rs`, supersede). It failed to compile until it carried the new field `anchored_kinds`.

A fifth, unplanned fact: `CollectionSchema::anchored()` now holds the default (`decision`) in one place, and `holds_anchors` reads it.

**Resolution:** All four are in the B2 commit. A box whose readme does not load keeps the old rule (`decision` only), so a damaged readme refuses nothing it did not refuse before.

## F-9 — B3 as planned would break four callers of file_entry and leave the children of a split uncommitted on the CLI route

**Valid:** dated 2026-11-23

**Observed:** Scout and build of B3 on `experiments` at 642463daf. Four differences from the plan:

1. The plan has a split `add` answer `{"index": <create answer>, "children": [...], "split": "..."}`. `file_entry` has five callers that read its answer as one created entry (`created["key"]`, `created["abs_path"]`): `box_add`, `file_decision`, `box_supersede_tracked` (`src/memory/intent/decisions.rs`), `promote` (`src/cli/boxes/promote.rs`) and the CLI `file` (`src/cli/boxes/write.rs`). A new top-level shape would break each. B3 answers the create answer of the index entry, plus `children` and `split`, so every caller names the index entry as before.
2. The plan gives `rewrite_entry` no new parameter. It has two more callers in `decisions.rs` (supersede, reaffirm) and the split itself calls it for the `**Part of:**` line. It takes `cap: Option<u32>` after `status` and returns the byte count of the new body; the callers in `decisions.rs` pass `None`, so a supersede or a reaffirm is not refused by the cap.
3. The plan lists tests in `src/memory/intent/boxes.rs` only. The CLI `file` created `vec![rel]`, the index file alone, so a `commit: new-entries` box left the children untracked and unlisted. B3 adds them to the files the run created and prints `split: <n> sections over the cap of <cap> B became child entries: <keys>` after the key (JSON: `split`, `children`). Test: `core_add_over_the_cap_files_the_children_and_commits_them_with_the_index` in `tests/cli_box.rs`, with a real git repository.
4. A refusal of the cap after a split started names every key written so far (`after_writes`). The plan asks for that; the index body is also checked against the cap before the first write, by an estimate (`2 * title + 24` bytes per part), because its true size needs the child keys.

**Resolution:** All four are in the B3 commit. Two test mistakes of mine, both fixed before the commit: an `old_string` that occurred 100 times, and two boxes whose notes had one title (keys are repository-wide).

## F-10 — S1 ran: the pass rule holds, but 20 of the 44 missed pairs reach no entry, and the plan was wrong in four places

**Valid:** dated 2026-11-23

**Observed:** B5 of the S1 plan on `experiments` at 7d1181fd1, with the dev binary built from that tree.

**The measurement.** `laws_anchor_fanout.py` (recipe in the `debug` box, `2026-11-23-count-the-laws-entries-that-an-edit-of-an-anchored-file`) reproduces the baseline of F-3: 56 (session, agent) pairs edited a file anchored by `gotchas`, 44 did not read the topic. Over those 44 pairs, 15 distinct paths were edited. No path maps to more than 1 of the 19 `laws` entries (pass: at most 3). A missed pair reaches at most 4 entries and 8193 B, against 40957 B for the whole topic. But 8 of the 15 paths map to no entry (`CLAUDE.md`, `Cargo.toml`, `.codescout/system-prompt.md`, `src/lsp/client.rs`, `src/memory/anchors.rs`, `src/tools/mod.rs`, `src/util/path_security.rs`, `src/librarian/catalog/audit/mod.rs`), so 20 of the 44 missed pairs reach no entry and 24 reach at least one. The rule as written caps the fan-out and says nothing about reach, so it passes while half the pairs get nothing. Blind spots are in the recipe (usage.db sees only MCP calls; the paths are the 26 of the old sidecar).

**Where the plan was wrong:**

1. Two of the 19 sections were over the cap of 8192 B (`MCP Binary Symlink`, 10753 B; the `cargo test` section, 11643 B), and neither has `##` headings that the split can cut at. The plan said to keep every section as it is. The operator chose to keep the cap and compress all 19 sections, dropping the narrative and keeping every path, command, number and date. Result: 20132 B in total, 3482 B at most. A mechanical check found 63 of 312 backticked tokens of the old text absent from the new text, almost all of them narrative examples; the full text stays in `HEAD` and in the `.history` of the topic.
2. The operator also asked to verify the facts. A subagent found 9 stale facts; I re-checked the files, lines and names of all 9 in the repository and they hold (for example `kotlin-lsp` is the server name in `src/lsp/servers/mod.rs`, `./scripts/rb.sh` and the alias `rb` exist, `scripts/stale-servers.sh` exists, the `exe_is_deleted` self-check is built for indexing, `create.rs` now propagates `entry_collection` at line 568, the settings of all four profiles deny native Bash). I did not run the scripts, so what `stale-servers.sh` prints is the subagent's reading. One stale clause survived the compression (`T-1` to `T-21` cited from a tracker that no longer cites them); I removed it by hand.
3. The plan's create call for the box (`collection` and `rel_path` together) is refused twice. The shape that works is `kind: collection` with `rel_path` and no `collection` key. Filed as a friction.
4. The `codescout` on the PATH is the release binary built before B2, so `codescout box laws add --anchor` on a `gotcha` was refused with the old text. The 19 entries were filed with a binary built from this tree. Until the next `./scripts/rb.sh` and `/mcp`, the live box CLI cannot anchor a `gotcha`. B7 says so in its handover.

Each `add` of a `commit: new-entries` box committed its own file, so the box has 20 commits of its own on `experiments`.

**Resolution:** The result is recorded in the ADR under `## Amendments`. The ADR stays `proposed`; S2 decides.

## F-11 — B6 as planned compares paths and thresholds a meaning layer that is blind to today's entries: built as a target check plus a words hint

**Valid:** dated 2026-11-23

**Observed:** B6 of the S1 plan on `experiments` at 46fb958d3. Four differences from the plan:

1. **Anchors compare as targets, not as paths.** The plan checks "a path shared with `entry.anchors`". A test of the door (`src/cli/boxes/door.rs`, `the_door_writes_anchors_by_key_on_an_opted_in_checkout`) files two decisions anchored at `src/a.rs#f` and `src/a.rs`; a path rule would refuse the second. Real decisions anchor different symbols of one file. The check is `anchors_overlap`: the same file and the same fragment, or one of the two on the whole file. Two symbols of one file do not clash.
2. **No meaning layer.** The plan refuses on a semantic distance (`DUPLICATE_MAX_DISTANCE`, `RELATED_MAX_DISTANCE`) taken from task A3. A3 is open: it needs about 40 title pairs that the operator labels, and F-6 shows that the index lacks entries filed since its last refresh, so a same-day duplicate is exactly what the layer cannot see. B6 builds the anchor layer as a refusal and a words layer as a hint: every add answers `related` (at most 3) for live entries that share at least two words with the title and at least half of the words of the shorter title. It refuses nothing, so no threshold is guessed. The rule is not calibrated; `related_by_words` says so. When A3 has its labels, the refusal threshold can replace or join the words rule.
3. **No new fields on `NewBoxEntry`.** The plan adds `distinct_from` and `anchors` to it, and sixteen literals name them. B6 adds `AddContext {anchors, distinct_from}` and `file_entry_in`; `file_entry` delegates to it with a default context. `file_decision` takes `distinct_from` as an argument and passes its anchors on. The CLI reads a top-level `distinct_from` array of the JSON (an unknown key is still refused, and the list of accepted keys now names it).
4. **The memory route gets no `distinct_from`.** The plan moves `fields.distinct_from` on `memory(box, add)`. That route cannot write anchors, and the words layer refuses nothing, so the key would have no effect. It returns when a layer there can refuse.

**Result:** An add whose anchor a live entry holds is refused with `NearDuplicate` (the key, the title and the anchor; hint: edit that entry, or send `{"distinct_from": ["<key>"]}`). Listed `related` entries are an anchor match declared distinct, then word matches. The CLI prints `related: <key> [anchor|words]; …` after the key, and `--json` carries `related`. Tests: 7 in `src/memory/intent/boxes.rs`, 1 over the real door in `decisions.rs`, 3 in `src/cli/boxes/write.rs`.

**Not found by tests, found by clippy:** three lints in my own code (`contains`, `sort_by_key`, `from_ref`), fixed before the commit.

## F-12 — Task A3 measured: title words and title embeddings do not separate duplicates from neighbours; the first 200 characters of the body help

**Valid:** dated 2026-11-23

**Observed:** Plan task A3 expected about 40 title pairs that the operator labels. It ran in two rounds, both labelled by Opus subagents from the entry bodies (the operator delegated the labelling). Round 1 had 40 pairs and only 2 `same`: too few, and both were already marked `duplicate`. Round 2 drew a pool of 885 records (every box entry, archived ones too, and the 584 files of `docs/issues/`) and 122 candidate pairs: 9 from explicit `duplicate of` links, 69 top pairs by title embedding, 24 pairs that only the words rule flags, 20 controls. Three labellers split the pairs and judged from the first 80 lines of both files, with `same`, `related` or `distinct`. Result: 22 `same`, 10 `related`, 90 `distinct`. The embedding is `all-MiniLM-L6-v2`, not the project's `CodeRankEmbed`, which could not run here.

**Ten of the 22 `same` pairs are a process link:** an `albert-feedback` finding and the `docs/issues` bug filed from it (same repro, same fix commit 7eab3a15d). They score cosine 0.94 to 0.99. No agent files these twice by accident. Scores below leave them out (12 `same` of 106 pairs).

| Signal | Precision | Recall |
|---|---|---|
| Words rule (the B6 hint) | 0.17 (8 of 47 flags) | 0.67 |
| Title cosine >= 0.5 | 0.16 | 0.92 |
| Title cosine >= 0.8 | 0.50 | 0.25 |
| Title plus first 200 body characters, cosine >= 0.6 | 0.21 | 0.92 |
| Same, cosine >= 0.7 | 0.31 | 0.67 |

Area under the curve, `same` against the rest: title cosine 0.73, title plus body 0.85, body alone 0.75. The 20 controls are all `distinct`, and 23 of the 24 rule-only pairs are `distinct`: overlap is necessary and far from sufficient.

**Why titles fail:** the same subject recurs in different entries: gate tests, a proposal and the decision that adopts it, one tool with different defects. The real duplicates with low title overlap were found only through explicit links (title cosine 0.43 to 0.54, for example `box edit changes the body only` against `no box verb can discharge a frontmatter field`).

**Limits:** the pair sample is not random, so precision is optimistic against an add that compares one title with 20 to 90 peers. Round 2 chose 9 pairs by a `duplicate of` link in the body, so the body signal is partly circular for those pairs (the body names the other entry). Pair 43 is a low-confidence `same`. One labeller counted a second occurrence of a flaky test as `same` (pair 51), against the brief. The labels are model output, and the operator has not reviewed them.

**Round 3, the project model (CodeRankEmbed-Q4_K_M, the local llama-server at 127.0.0.1:48081, no prefix, as the repo's benchmark found best).** Same 122 pairs, scores without the 10 process links (12 `same` of 106):

| Text embedded | Area under the curve | Best precision at recall >= 0.66 | Best precision at recall >= 0.9 |
|---|---|---|---|
| MiniLM, title | 0.73 | 0.16 | 0.16 |
| CodeRankEmbed, title | 0.80 | 0.44 | 0.18 |
| CodeRankEmbed, title + 200 body characters | 0.89 | 0.67 (8 of 12 flags, threshold 0.78) | 0.23 |
| CodeRankEmbed, title + 800 body characters | 0.82 | 0.37 | 0.18 |
| CodeRankEmbed, title + 2000 body characters | 0.83 | 0.34 | 0.34 |

The project model beats MiniLM, and a short body helps most. A longer body does not help (the later text of a body, such as repro steps and logs, is probably shared by neighbours that are different problems; not tested). The thresholds are tuned on the same 12 positives, so they are a best case. The body signal stays partly circular (9 pairs were picked by a body link). At recall 0.9 about 3 of 4 flags are false. An add would need an embedding call for the new entry and the vectors of its peers, so the llama-server must run.

**Decision for the plan:** keep the words hint with its cap of 3 and no refusal. The strongest signal found is CodeRankEmbed on the title plus the first 200 body characters. Link a feedback finding to its issue by key.

**Round 4, held-out (thresholds fixed before labelling: 0.62 and 0.78 on CodeRankEmbed title + 200 body characters).** 77 pairs not used before, labelled by three Opus subagents from the bodies: 2 `same`, 11 `related`, 64 `distinct`. By stratum: 8 pairs at >= 0.78 gave 1 `same` and 3 `related`; 30 pairs in 0.62..0.78 (sampled from 423) gave 1 `same` and 6 `related`; 25 pairs in 0.45..0.62 (sampled from 39,547), 4 pairs that only the words rule flags and 10 controls were all `distinct`. So at >= 0.62 the precision for `same` is 2 of 38 (0.05), and 11 of 38 (0.29) for `same` or `related`. Round 3 reported 0.67 at 0.78: that was tuned in-sample on 12 positives and does not hold. The held-out pool is also harder than round 2: round 2 had taken the top 69 pairs, so the obvious duplicates were already used. The bodies of the `distinct` high scorers show the pattern again: different mutations of one review (pairs 60, 64), different leases of one pool (51), a proposal and the decision that adopts it (41, `related`).

**Decision for the plan (final for A3):** the words hint stays as built, capped at 3, with no refusal. No similarity threshold, word or embedding, refuses or auto-edits an add. The embedding signal finds neighbours that a reader of the new entry should open (29% `same` or `related` at >= 0.62), not duplicates (5%). If it is built, it is a `related` hint only and needs the llama-server at add time. Files: `a3v3_*` in the session scratchpad. Files: `a3v2_*.json` and `a3_*.py` in the session scratchpad, which a reboot clears; the pair list and labels belong in a `debug` box entry if the work continues.

## F-13 — S2 replayed before the build: delivery at the path reaches 8.7% of (session, agent) pairs, the pass rule cannot fail, and reach is the open question

**Observed:** A replay of the S2 rule over `.codescout/usage.db` (216,692 rows with a session, 2026-10-26 to 2026-11-24; 1,168 (session, agent) pairs, 952 of them subagents). The rule: a codescout call whose `path` or `file_path` argument names a file that a `laws` entry anchors gets one line (`- [[key]] title`) per entry, once per pair, plus one header line per file. The `laws` box as it is today: 19 entries, all `in-force`; 9 have anchors, on 15 files; 10 have none.

| Measure | Today's anchors | Anchored also at the files the entry names |
|---|---|---|
| Pairs that receive at least one line | 102 of 1,168 (8.7%) | 160 (13.7%) |
| Bytes per pair, average (max) | 27 (918) | 44 (1,131) |
| Pairs that edit any file / a `laws`-anchored file | 515 / 34 | 515 / 54 |
| (pair, anchoring entry) at an edit | 46 | 75 |
| delivered before the first edit / only in the edit's answer | 38 / 8 | 66 / 9 |

The what-if column adds 13 anchors to 5 entries, each a file that the entry's body already names (`s2_named_files.json`).

**What follows for S2:**
- The ADR pass rule ("delivered or read" rises from 9.4% to at least 50% of the combinations) cannot fail. An edit call carries its own path, so every (pair, anchoring entry) combination at an edit is delivered by construction: 46 of 46. The informative part is the order: 38 of 46 (83%) arrive at a read before the edit, and 8 arrive in the edit's answer, after the change.
- The byte rule holds by a wide margin: 27 B per pair on average against the 2 KB limit.
- Reach is small. Only 34 of the 515 pairs that edit a file edit one that a `laws` entry anchors; the baseline of F-3 had 164 such pairs on the topic anchors. Five anchor files are archived issues with 0 calls in the window.
- The 8 paths of the S1 reach gap carry 1,351 calls (`src/lsp/client.rs` 373, `src/util/path_security.rs` 352, `CLAUDE.md` 233, `Cargo.toml` 161, `src/memory/anchors.rs` 72, `src/librarian/catalog/audit/mod.rs` 56, `.codescout/system-prompt.md` 52, `src/tools/mod.rs` 52). No `laws` entry anchors any of them, and no entry body names any of them.

**Code facts for the build (read 2026-11-24):**
- The place: a post-phase engine like `emit_operator_rules` (`src/engines/emitters.rs`), which appends `trailing_block`s and records each delivery in the `GuideLedger`. `call_tool_inner` only wraps the dispatch; the fan-out runs in `Tool::call_content` (`src/tools/core/types.rs`), which already reads `input.get("path")` before `self.call` consumes the input (`write_path`).
- A subagent has its own ledger: `adopt_request_conversation` (`src/server.rs`) keys it by the stamped principal `<session_id>/<agent_id>`, so a line delivered to the parent is still delivered to its subagent. Without the companion stamp, parent and subagent share one ledger.
- The lookup: `open_box` (`src/memory/intent/boxes.rs`) reads a box from its folder through `load_collection_lenient` and `lifecycle::listing::rows`; each row has `meta.anchors` and `live`. The engines are sync and run under the ledger lock, so the lookup must run before the lock.

**Blind spots:** the replay sees codescout calls only. A native `Read` or `Edit`, and a `run_command` that reads a file, carry no path that the server sees. A pair is counted from its first call, with no minimum of calls. The `laws` entries are one day old, so no pair in the window could read them by name: the replay measures delivery, not use.

**Re-run:** `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_replay.py <repo root> [s2_named_files.json]`.

**Every box, not only `laws` (operator, 2026-11-24: "we now have boxes").** The same rule over the live anchored entries of all 12 boxes (`s2_replay_boxes.py`): 33 entries on 65 files, 20 of them in `adr`, 9 in `laws`, 2 in `horizon`, 1 each in `context-migration` and `residuals`. `bugs`, `frictions`, `debug`, `runtime`, `albert-feedback`, `recon` and `work-streams` anchor nothing.

| Measure | `laws` only | Every box |
|---|---|---|
| Pairs that receive at least one line | 102 (8.7%) | 392 (33.6%) |
| Pairs that edit an anchored file, of 515 that edit | 34 | 109 (21.2%) |
| (pair, entry) at an edit; delivered before the edit | 46; 38 (83%) | 289; 252 (87%) |
| Bytes per pair: average, p95, p99, max | 27, -, -, 918 | 234, 1220, 2758, 4849 |
| Most entries to one pair | 4 | 20 |

The anchors match by file: an anchor `src/server.rs#symbol` delivers on any call with path `src/server.rs`. The 2 KB average holds, but about 1% of pairs pass 2.7 KB. The 8 paths of the S1 reach gap still reach nothing: no entry of any box anchors them.

**Re-run (every box):** `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_replay_boxes.py <repo root>`.

**Valid:** dated 2026-11-24

## Template for new entries

<!-- New F-N / W-N entries land above this line. -->
