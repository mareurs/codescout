---
kind: entry
status: fixed-verified
title: A project that was never indexed returns empty from search_by_description and nothing says why
tags:
- index
closed: 2026-12-18
created: 2026-12-11
entry_kind: friction
friction_kind: other
log:
- '2026-12-11 inbox created codescout:9bc9a030-9ee0-45b0-b9d1-9848f413bdb5'
- '2026-12-18 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 9bc9a030-9ee0-45b0-b9d1-9848f413bdb5
severity: low
status_since: 2026-12-18
tool: search_by_description
---

Found 2026-12-11 while asking why a supervisor session never used semantic search.

Measured (external consumer `.codescout/usage.db`, 2026-11-29 to 2026-12-11): 31 `search_by_description` calls against 3590 `grep` and 1593 `symbols`. 28 of the 31 returned an empty result (233 or 241 bytes) with the hint "No chunks are indexed under project id `consumer`". The concept-grep detector fired 14 times in about 1900 greps, always `no_hits` or `off`.

Cause: `code_chunks` in Qdrant held 0 points for `consumer` (42 other projects had them). `auto_index` in project.toml covers libraries only (`src/agent/mod.rs`). The companion SessionStart hook reindexed only when `index-state.json` existed, so a never-indexed project got no first index and no warning. The `index: not_indexed` line appears only in `workspace(activate)` output.

Scope: 21 of 30 projects that have a `.codescout/project.toml` had no chunks. Active in the last 14 days and not indexed: eduplanner-mobile (327 calls), researcher (57), codex (48), claude-code (8).

Done: `codescout index` on external consumer (8748 chunks, 151 s), a conceptual query then returned the right files. claude-plugins 6a584b88 adds one `INDEX: none` line at SessionStart for a project without `index-state.json` (not pushed, not released to the profiles).

Detector refusals are not part of this friction. The concept-grep detector refused `scope_file` (805), `scope_glob` (323) and `regex_syntax` (321) of about 1900 greps in external consumer. The two external consumer greps that prompted this were lookups of names the agent already held, which the open bug `2026-12-08-concept-search-detector-the-regex-syntax-veto-fires-on-any` also counts as lookups. That bug measured the veto on codescout data and concluded not to relax it; precision on external consumer was not recomputed.

Open: one call (id 14452, 2026-12-04 12:08) returned results with no index; not explained. eduplanner-mobile and researcher were the two other active projects without an index; both were indexed the same day.

## Now

2026-12-13, checked on HEAD: the codescout side says why. An empty `search_by_description` on a project with no chunks returns "No chunks are indexed under project id `X` ... Run codescout index." (`empty_result_scope_hint`, `src/tools/semantic/semantic_search.rs`), and `workspace(activate)` prints an `index:` line (`up_to_date` here; `not_indexed` for a never-indexed project). The hint arrives only after the first empty call, so the gap is the early signal: the SessionStart line in claude-plugins `6a584b88`, which is not pushed or released. Nothing is left to change in this repository; keep the entry until that line ships and a never-indexed project's calls are counted again.

## Closed

Re-measured 2026-12-18: fix claude-plugins 6a584b88 (release 1.27.7, installed) plus codescout 310f37a32 (empty-result hint). Replay in a never-indexed scratch repo: search_by_description answers with the not-indexed hint, not a silent empty list.
