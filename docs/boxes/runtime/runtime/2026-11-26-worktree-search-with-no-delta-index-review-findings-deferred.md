---
kind: entry
status: done
title: 'Worktree search with no delta index: review findings deferred (five Minors and the missing positive end-to-end test)'
closed: 2026-11-26
created: 2026-11-26
entry_kind: residual
log:
- '2026-11-26 open created codescout:a5f8cd5e-dfe7-4626-ba3f-9266eec239a6'
- '2026-11-26 open -> done codescout:4d587796-97c7-4017-a03b-fa6004d082db'
status_since: 2026-11-26
topics:
- semantic-search
---

**Where from:** the final review of the no-delta worktree fallback of `semantic_search` (commits 8da0a7c81 to fea8674e4, 2026-11-26): an Opus reviewer's Minors and one of my rulings. Design and plan: `docs/superpowers/specs/2026-11-25-worktree-semantic-search-without-delta-design.md` and `docs/superpowers/plans/2026-11-25-worktree-semantic-search-without-delta.md`.

1. **No timeout on the git call. DONE 2026-11-26 (`0eddf9fb1`, patch-id 4e4cf5461a02): the scan runs in `spawn_blocking`, and `scan_time_with_a_large_untracked_tree` (ignored test) measured 81 ms for 10,000 and 790 ms for 100,000 untracked files not ignored, on tmpfs; the latency stays linear and is not bounded.** The spec asks for one. `approximate_changed_paths` (`src/retrieval/worktree_changes.rs`) runs a synchronous `git2` diff with a recursive untracked scan inside an async fn, for the worktree and for main. A large untracked directory that is not ignored slows every search from a no-delta worktree. Not measured. Closes when a bound or a `spawn_blocking` walk exists, or a measurement shows it never matters.
2. **The count includes files that are never indexed. DONE 2026-11-26 (`bea0dac23`, patch-id c13c820be110): `could_be_indexed` in `src/retrieval/sync.rs` filters the set by the walk's language and skip-dir gates; `[ignored_paths]` patterns are not applied, so the set can over-include. Markdown stays, because mode=full serves it.** The `N` in `approximate_note` and the `MAX_APPROX_EXCLUDED` cap count lock files, images and markdown in code mode. Closes when the set is filtered by the rules of `indexable_files` (`src/retrieval/sync.rs`).
3. **The no-index hint does not say which cause fired. DONE 2026-11-26 (`1be81ac8e`, patch-id c6874e1bab06): `NoIndexCause` gives main-empty and changed-set-unknown their own hints.** `worktree_no_index_hint` lists three causes. When main holds no chunks, "run `index(action="build")` here" is the wrong advice; main must be built. Closes when the two cases get two hints.
4. **sqlite can return a short page. DONE 2026-11-26 (`294b33c2a`): the query doubles `k` until `limit` rows survive.** `src/retrieval/sqlite_code_store.rs` filters `exclude_paths` after the KNN with `k = limit * 4` (its own comment says so), so a long exclusion list can leave fewer than `limit` results that look complete. The Healthy worktree path has the same property.
5. **A store fault is now an error, not the hint.** The `NotIndexed` branch calls `project_has_chunks` before it answers. Accepted by the reviewer.
6. **No positive end-to-end test of the `NotIndexed` wiring. DONE 2026-11-26 (`fed3b52d1`, `2bda443e7`): `SemanticSearch::call` is `prepare`, `from_env`, `execute`, and `semantic_search_wiring_tests` drives `execute` with an injected store and embedder over a real linked worktree. Two mutations of `include_archived` in `execute` were each killed by the intended test. Was blocked 2026-11-26: `merge_embed_config` lets an exported `CODESCOUT_EMBEDDER_URL` beat the project's `[embeddings].url` (`src/retrieval/config.rs`), and `SemanticSearch::call` builds its client with `from_env`, so a fake server cannot be pointed at without process-global env (and this machine exports that variable). Needs a client seam in the tool.** It needs a fake embedder server, which `SemanticSearch::call` cannot take by injection. If `&main_repo, &worktree_root` are swapped at the call, the fallback silently returns the old hint and no test fails. Two negative end-to-end tests and `approximate_main_opts` are pinned. Closes when a test serves an embedding endpoint on `127.0.0.1:0` and checks a ranked result.

## Closed

Items 1, 2, 3, 4 and 6 are done (commits 1be81ac8e, bea0dac23, 0eddf9fb1, 294b33c2a, fed3b52d1, 2bda443e7). Item 5 was accepted by the reviewer. The full gate has not run on these commits yet.
