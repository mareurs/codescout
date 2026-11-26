---
kind: entry
status: open
title: 'semantic_search returns chunks of archived documents: files under archive/ and status archived are never filtered'
anchors:
- src/tools/semantic/semantic_search.rs sha256:04ad07a468ab3c474449b8940525d961a14bb6d3c0cf6da5d39a3da96bddcba8
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 edited:severity codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
severity: high
status_since: 2026-11-26
---

**Summary:** `semantic_search` in mode `full` returns chunks of archived documents, so an agent reads closed work as live. `doc find` hides `status: archived` by default; the chunk index has no such rule. The only exclusion is a hand edit of `[ignored_paths]` in the untracked `.codescout/project.toml`, which holds on one machine and names one directory.

**Symptom:** query `Retrieval Stack Session Residuals 2026-05-07`, mode `full`, limit 8, in the codescout checkout (2026-11-26, HEAD `9575ef0cb`): 4 of 8 results are archive files: `docs/issues/archive/2026-09-26-running-retrieval-stack-is-defined-nowhere.md` (twice), `docs/issues/archive/2026-09-24-residual-detect-unregistered-worktree-dirs.md`, `docs/issues/archive/2026-11-09-memory-embedder-hint-names-the-qdrant-stack-on-every-backend.md` and `docs/plans/archive/2026-07-25-embedding-transport-consolidation.md`. The tracker the query names, `docs/trackers/archive/2026-05-07-retrieval-session-residuals.md`, is absent, because this machine's `.codescout/project.toml` lists `docs/trackers/archive/**` in `[ignored_paths]`.

**Reproduction:** `semantic_search(query="Retrieval Stack Session Residuals 2026-05-07", mode="full", limit=8)`, then `grep -n 'archive' .codescout/project.toml`.

**Root cause:** not read yet. Established: `doc find` hides only the literal status `archived` (`src/librarian/tools/find.rs`, test `status_in_filter_disables_archived_default`). Files in `docs/issues/archive/` carry `status: fixed`, so a filter on `status = 'archived'` would miss them. A pattern list that names `patterns` replaces `default_ignored_patterns` (`src/config/project.rs:186-190`), so a tool that writes it can drop the defaults.

**Evidence:** the result list above; the `[ignored_paths]` block of `.codescout/project.toml` lines 5-13.

**Fix:** proposed, not implemented (an ADR; confidence medium-low).
- A markdown file is "archived" when its status is `archived`, or its path holds the segment `archive/`. Source files never count: a repository may keep code under a directory named `archive`.
- `semantic_search` takes one parameter, `archived`, with three values: `exclude` (the default), `only` and `include` (mixed). `only` serves a search of past work; `include` serves a search of everything. `doc find` keeps `include_archived`; the two should agree on the meaning, so decide whether `doc find` also takes `archived: only`.
- No config and no skill step: the skill that archives a tracker changes nothing outside the tracker.
- Change scenarios absorbed: another archive directory name; a tracker archived by `doc(move)` or `doc(update)`; a second machine that clones the repository.
- Revisit when the filter costs a measurable amount per query, or when a user needs archived results by default.
- Not established: the cost of the join with catalog status in the chunk query; how `grep` should treat archive paths (it is out of scope here).

**Tests added:** none.

**Resume:** read the chunk query behind `semantic_search`; write a test with one live and one archived file (status `archived`, and status `fixed` under `archive/`) for each of the three `archived` values.
