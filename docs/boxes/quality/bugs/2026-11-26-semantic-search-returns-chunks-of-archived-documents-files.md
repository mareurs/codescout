---
kind: entry
status: fixed
title: 'semantic_search returns chunks of archived documents: files under archive/ and status archived are never filtered'
anchors:
- src/tools/semantic/semantic_search.rs sha256:04ad07a468ab3c474449b8940525d961a14bb6d3c0cf6da5d39a3da96bddcba8
closed: 2026-11-26
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:severity codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 open -> landed codescout:4d587796-97c7-4017-a03b-fa6004d082db'
- '2026-11-26 landed -> fixed codescout:4d587796-97c7-4017-a03b-fa6004d082db'
severity: high
status_since: 2026-11-26
---

**Summary:** `semantic_search` in mode `full` returns chunks of archived documents, so an agent reads closed work as live. `doc find` hides `status: archived` by default; the chunk index has no such rule. The only exclusion is a hand edit of `[ignored_paths]` in the untracked `.codescout/project.toml`, which holds on one machine and names one directory.

**Symptom:** query `Retrieval Stack Session Residuals 2026-05-07`, mode `full`, limit 8, in the codescout checkout (2026-11-26, HEAD `9575ef0cb`): 4 of 8 results are archive files: `docs/issues/archive/2026-09-26-running-retrieval-stack-is-defined-nowhere.md` (twice), `docs/issues/archive/2026-09-24-residual-detect-unregistered-worktree-dirs.md`, `docs/issues/archive/2026-11-09-memory-embedder-hint-names-the-qdrant-stack-on-every-backend.md` and `docs/plans/archive/2026-07-25-embedding-transport-consolidation.md`. The tracker the query names, `docs/trackers/archive/2026-05-07-retrieval-session-residuals.md`, is absent, because this machine's `.codescout/project.toml` lists `docs/trackers/archive/**` in `[ignored_paths]`.

**Reproduction:** `semantic_search(query="Retrieval Stack Session Residuals 2026-05-07", mode="full", limit=8)`, then `grep -n 'archive' .codescout/project.toml`.

**Root cause (read 2026-11-26):** the chunk payload (`src/retrieval/payload.rs` `CodePayload`) has no archived or status field, and both stores exclude only an exact list of `file_path` values (`build_query_filter` in `src/retrieval/qdrant.rs`; `SqliteVecCodeStore::query` post-filter). `stream_index` (`src/retrieval/sync.rs`) skips every chunk whose id the server holds, and the id is project + path + start_line + content_hash, so a flag derived from frontmatter status goes stale on unchanged chunks; a flag derived from the path stays fresh, since a move changes every id. Box entries have no `archive/` directory (73 of 164 entries in `docs/boxes/quality/bugs` are `fixed`, 0 are `archived`). Established: `doc find` hides only the literal status `archived` (`src/librarian/tools/find.rs`, test `status_in_filter_disables_archived_default`). Files in `docs/issues/archive/` carry `status: fixed`, so a filter on `status = 'archived'` would miss them. A pattern list that names `patterns` replaces `default_ignored_patterns` (`src/config/project.rs:186-190`), so a tool that writes it can drop the defaults.

**Evidence:** the result list above; the `[ignored_paths]` block of `.codescout/project.toml` lines 5-13.

**Fix:** implemented 2026-11-26. Decision: [[2026-11-26-semantic-search-hides-archived-chunks-at-query-time-by-a]]. Commits: `e7a0d9c5c` (the path rule), `2e05345b2` (filter and bounded refetch in `search_in`), `986857161` (the `include_archived` parameter and the note), `294b33c2a` (sqlite short page).
- Decided 2026-11-26 (user): a markdown file is "archived" when its path holds the segment `archive`. Status is not used: a status-derived payload flag goes stale on unchanged chunks (see Root cause), and 1065 of the 1190 files in `docs/issues/archive/` hold `status: fixed`. Source files never count: a repository may keep code under a directory named `archive`. Closed box entries (`status: fixed` and so on, no `archive/` directory) are out of scope for this fix.
- Mechanism: a query-time predicate in `RetrievalClient::search_in` over the stored path. No payload field, no sidecar field, no reindex (the ADR lists why those lost).
- `semantic_search` takes `include_archived` (default false), the name `doc find` uses. The `only` mode is deferred. When chunks were hidden, the response carries `hidden_archived` and `include_archived_hint`.
- No config and no skill step: the skill that archives a tracker changes nothing outside the tracker.
- Change scenarios absorbed: another archive directory name; a tracker archived by `doc(move)` or `doc(update)`; a second machine that clones the repository.
- Revisit when the filter costs a measurable amount per query, or when a user needs archived results by default.
- Not established: the cost of the join with catalog status in the chunk query; how `grep` should treat archive paths (it is out of scope here).

**Measured usage (2026-11-26, from agent transcripts):** 112 `semantic_search` calls in 53 sessions (2026-09-02 to 2026-11-24; duplicates and the analysing session removed). 21 used mode `full`: 17 showed results, 3 were buffered (their paths are not visible, so every archive count is a lower bound) and 1 was rejected by the user. Of the 17, 13 returned at least one `archive/` result. Of those 13, the agent ignored the archive results 11 times, used them once (an archived August bug cited as prior art) and left one unclear; 0 were misled. 2 of 112 calls wanted past documents. Data, brief and script: `docs/research/data/2026-11-26-semantic-search-archive-usage/`. **Caveat (operator):** `semantic_search` is little used because it is not well advertised, and that is still under measurement, so these numbers describe present habits and are not law. Haiku agents judged every verdict, and silent misleading is hard to see, so "0 misled" is weak evidence. The severity stays `high` until the usage measurement lands.

**Scope (operator, 2026-11-26):** the empty returns of `semantic_search` are fixed in the same task (correction, 2026-11-26: a first count of "empty" calls was wrong, because it counted calls whose result text has no `file_path`: buffered results, refusals and one rejected call). Of the 112 calls, 9 returned `results: []`: 7 from worktrees without a delta index (all dated 2026-11-24 or earlier; the fallback to main's index landed in `561629570` on 2026-11-25) and 2 probes with a bad `project_id`. None of the 21 `full` calls was empty. What remains of the empty returns is to be read in the code. Watch this area for adjacent defects and missing tests, and file each one.

**Tests added:** `retrieval::archived::tests::archived_path_rule`; in `retrieval::search::archived_filter_tests`: the drop keeps order, `include_archived` keeps all, a short page is refetched, an exhausted store ends the loop, the round bound stops an endless store, the overlay is filtered, limit-with-offset is cut after the drop; in `tools::semantic`: the option copies keep `include_archived`, the schema lists it, `apply_archived_note`, the compact formatter shows the hint; `retrieval::sqlite_code_store::tests::exclusions_that_dominate_the_neighbourhood_still_fill_the_page`.

**Verified (2026-11-26, restarted server on the fix build):** the Reproduction returns 8 results, 0 under `archive/` (before: 4 of 8), with `hidden_archived: 10` and `include_archived_hint` in the response. Fix commits (SHA, patch-id): `e7a0d9c5c` 0b050239f158; `2e05345b2` 71a800e004ab; `986857161` 515fb18d2a9c; `294b33c2a` 35f668200149; `986db8d58` 96e1b7d2512d (review fixes: sqlite `k` ceiling, the hidden count, no useless refetch). Residual: the positive end-to-end test of the no-delta worktree fallback needs a client seam (residual entry, item 6); a short page can show `truncated: false` when over 15/16 of the fetch window is archived (rare; the hint is present then).

## Closed

Fixed by e7a0d9c5c, 2e05345b2, 986857161, 294b33c2a, 986db8d58. The repro query returns 0 archived results of 8 on the fix build (before: 4 of 8) and reports hidden_archived.
