---
kind: entry
status: accepted
title: The artifact-identity series ends on the derived index alone; backward compatibility with the old catalog is not a goal
anchors:
- src/librarian/writers_boundary_tests.rs#the_tool_context_holds_no_catalog sha256:0f49bad85ecaeb62d3ed17cfd0fb9496521924e4c2b2c4dae8505930be24e42c
confidence: high
created: 2026-11-24
entry_kind: decision
log:
- '2026-11-24 accepted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-27 accepted confirmed codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
- '2026-12-04 accepted confirmed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-20 accepted confirmed codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
source: operator, 2026-11-24
status_since: 2026-12-20
---

**Decision:** The new system (the per-checkout derived index and the files it reads) must be functional, simple and efficient; compatibility with the machine-wide old catalog is not a goal, and the old catalog stays only as the source of one migration, then goes.

**Scope:** The artifact-identity series after E6b: every `doc` write and read, the box verbs, the worktree overlay, the guard, and the typed state that lives only in the catalog today (params, typed events, typed links, written entry citations). Not covered: the design of the file home for that typed state (a separate decision), and the order of the slices (the series plan).

**Context:** 2026-11-24, after E6b landed on `experiments` at `40cb8c421`. E6 kept two arms: the derived arm for an opted-in checkout and the old arm for the rest, chosen by `derived_writes_open`, with the rollback switch `CODESCOUT_DERIVED_WRITES=0` and an opt-in test (decision D3 of [[2026-11-22-artifact-identity-e6-e8-remeasure]]). Each later slice would have had to keep both arms in step. The operator decided on 2026-11-24: "nu prea ma intereseaza BW compatibility, doar poate pana se face migrarea si gata" (backward compatibility does not matter, only until the migration is done), and that the new system must be functional, simple and efficient. The same day the operator took the same decision for the batched-worktree slice of another session. It is recorded as D11 in [[2026-11-22-artifact-identity-e6-e8-remeasure]]. A read-only census of the catalog (550 MB, 70 git roots plus 341 rows under no git root) found little state with no file source: 118 augmentations, 181 typed events, 65 typed links and 13 written entry citations, machine-wide. Rows, scan citations and `cites` links are rebuilt from the files. The overlay's own state (`worktree_fork`, `worktree_merge`, `worktree_of`) is dropped, not migrated.

**Alternatives considered:**
- Keep D3: two arms until every repository on the machine opts in. Lost: every slice pays for two arms and their tests, against the rule "replace an old way; never add a second" (CLAUDE.md, IRON LAW 1), for repositories whose catalog state is small enough to migrate once.
- A permanent compatibility layer that reads the catalog when the derived index lacks a fact. Lost: a read that mixes two stores is the failure E6 R1 refuses ("a fallback would mix stores"), and the layer would never go.
- Delete the catalog with no migration. Lost: the 118 augmentations, 181 typed events, 65 typed links and 13 written citations have no file source and would be lost.

**Consequences:**
- Now easier: one model and one code path per verb; no opt-in gate, no rollback switch and no opt-in test; E7 and E8a become one series, and the overlay, shadow rows and `graft` go with the catalog.
- Now harder: the migration must be complete before deletion, because a deleted catalog cannot be read again; a repository that is not migrated loses its typed state; a regression has no rollback switch, so the remedy is a fix or `git revert`.

**Change scenarios absorbed:** A new verb or box needs one implementation, not two arms. A new machine or a fresh clone needs only the files, with no machine-wide database to resume. Removing the catalog later touches no verb, because no verb reads it.

**Revisit-when:** The migration finds catalog state that cannot be given a file home without loss; or a repository is found that must keep the old catalog working.

**Anchored:** to `src/librarian/writers_boundary_tests.rs#the_tool_context_holds_no_catalog`, the guard that `ToolContext` holds no old-catalog connection and that a server start opens none (E8-4); the opt-in gate `derived_writes_open`, the rollback switch and the old-row refusal are gone. The series is not finished: E8-5 deleted the old store (`catalog/`), and E8-6 deletes the cutover code after the migration run; the migration finding in Revisit-when is the prompt to read this decision again. The decision it put under review is superseded by [[2026-12-05-the-sqlite-vec-artifact-vectors-live-in-a-per-checkout]].

**Evidence:** D11 in [[2026-11-22-artifact-identity-e6-e8-remeasure]] (experiments `2879e184e`); the two arms it replaces: `derived_writes_open` (`src/librarian/tools/mod.rs`), `ROWS_STOPPED_REMEDY` (`src/librarian/tools/old_row.rs:395`).

## Reaffirmed

2026-12-04: E8-4 deleted old_row.rs with ROWS_STOPPED_REMEDY (the old anchor) and removed ToolContext.catalog and the startup open of the machine catalog. The decision holds; its anchor moves to the guard that keeps the context free of a catalog connection.

2026-12-20: Checked at the bytes. The decision holds. The guard `the_tool_context_holds_no_catalog` gained one assert: `ToolContext` has no `old_catalog` field. The Anchored paragraph says the series is not finished; since then E8-5 deleted `catalog/` (e6b8d3df1) and E8-6 T4 deleted the migration source, the cutover and the old-catalog reader (d61a68179). `src/librarian/catalog` and `src/librarian/derived/old_catalog.rs` do not exist.
