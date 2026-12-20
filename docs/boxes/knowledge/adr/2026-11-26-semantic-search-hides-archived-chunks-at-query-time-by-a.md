---
kind: entry
status: accepted
title: semantic_search hides archived chunks at query time, by a path rule in search_in
anchors:
- src/retrieval/archived.rs#is_archived_path sha256:25ba97314a92c5558208034177a4136cdc922a0ce9c4e2a5d2e7200858f08f1c
- src/retrieval/search.rs#RetrievalClient/search_in sha256:c1b32f3dd4547d17babb965fb6049031374e0d69da0ede8519304c731dac6b56
created: 2026-11-26
entry_kind: decision
log:
- '2026-11-26 accepted created codescout:4d587796-97c7-4017-a03b-fa6004d082db'
- '2026-11-27 accepted confirmed codescout:anonymous'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
status_since: 2026-12-20
---

**Decision:** `RetrievalClient::search_in` drops chunks of archived documents from every `semantic_search` query unless the caller passes `include_archived=true`. A document is archived when it is markdown under a directory named `archive` (`is_archived_path`). The filter reads the stored path at query time. It refetches, a bounded number of rounds, when the drop leaves a page short, and it reports the count as `hidden_archived`.

**Scope:** every query through `search_in`: main, worktree overlay, library scopes. It does not cover closed box entries (`status: fixed`, no `archive/` directory), `grep`, or `doc find` (which has its own `include_archived`). See the dated amendment for `archived=only`.

**Context:** 2026-11-26. 4 of 8 results of the bug's query were archive files. The chunk payload has no archived field, and `chunk_id` is project + path + start line + content hash, so `stream_index` skips every chunk whose id the store holds.

**Alternatives considered:**
- A payload field written at index time from frontmatter status: goes stale on unchanged chunks, and `docs/issues/archive/` files carry `status: fixed`.
- A payload field derived from the path: needs a migration and a new argument on `CodeVectorStore::query` and `query_overlay` across Qdrant, sqlite-vec and five test fakes.
- A list of archived paths in the index sidecar: travels through `exclude_paths`, which `worktree_search_opts` and `approximate_main_opts` overwrite.
- Overloading the `language` field: a hack that breaks `mode=full` filters.

**Consequences:** now easier: no reindex, no schema change, the rule always matches the current path, and one place decides. Now harder: a page may cost up to 3 extra fetches when archived chunks dominate the top; the store still returns archived rows that `search_in` then drops.

**Change scenarios absorbed:** another archive directory name (one predicate); a tracker moved into `archive/` (the next query sees it); a second machine that clones the repository (no local config).

**Revisit-when:** the extra fetch costs a measurable amount per query: then push the predicate into the stores. That needs a payload field written at index time, the alternative rejected above, because Qdrant has no path-segment match without one. Or a user needs archived results by default, or an `only` mode. Or the next request: hide closed box entries (`status: fixed`, no `archive/` directory). A path rule does not absorb that one; it needs a status signal, so it reopens the payload-field choice.

**Evidence:** `src/retrieval/archived.rs` `is_archived_path`; `src/retrieval/search.rs` `RetrievalClient::search_in`, `ARCHIVED_REFETCH_ROUNDS`; `src/tools/semantic/semantic_search.rs` `apply_archived_note`. Commits `e7a0d9c5c`, `2e05345b2`, `986857161`.

## Amendments

**2026-11-27.** The `archived` filter exposes `exclude` (default), `only`, and `include`. `only` admits Markdown in code mode and uses the same indexed-path rule. `include` allows archived results in full mode, and `include_archived=true` is its alias when `archived` is omitted. The bounded refetch now handles both directions. If its window leaves a short page with more eligible results possible, the response reports truncation. Archive-only searches work on existing indexes.

## Reaffirmed

2026-12-20: Checked at the bytes. The decision holds. `search_in` changed in two lines: both store queries pass `opts.path` (the path filter of f6eab9a60). The archived rule is untouched: `is_archived_path` is unchanged, `ARCHIVED_REFETCH_ROUNDS` is 3, and the page reports `hidden_archived`.
