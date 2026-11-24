---
id: '22da747e854dd556'
kind: research
status: draft
title: 'E6 to E8 re-measured after E5a: what is left and what must be decided'
---

# E6 to E8 re-measured after E5a: what is left and what must be decided

Written 2026-11-22, after E5a merged into `integration/identity-e4-e8-20261117` at `db5a0b044`. Three read-only Sonnet scouts read integration at `db5a0b044` and `experiments` at `d79b4248a` (merge base `55ebb2afd`). The controller checked the load-bearing claims at the bytes (marked **checked**). Raw reports: `docs/research/data/2026-11-22-e6e8-remeasure-{e6,e7,e8}.txt`. This updates `docs/research/2026-11-22-artifact-identity-e5-e8-rescout.md` (id `42c34d3decd3e8d7`).

## What changed since the re-scout

- **The merge is no longer small.** `experiments` changed 110 files under `src/`, `tests/` and `scripts/` since the merge base (the 269-commit count is inflated by a rebase). `git merge-tree` conflicts in 9 files (**checked**): `doc_ref.rs`, `find.rs`, `get.rs`, `src/memory/intent/boxes.rs` (10 hunks, about 1,287 conflict lines), the horizon and residuals `add.py` scripts and their tests (modify/delete: experiments replaced them with the core `box add`), and one bug entry. `doctor.rs` and `update.rs` now merge clean. `doc_ref.rs` and the bug entry hold one bug fixed twice (integration `bc6f36511`, experiments `fcf56da08`).
- **The old catalog is machine-wide** (**checked**): `~/.local/share/librarian/catalog.db`, 549 MB, 8,661 artifacts from many repositories. The checkout's `.codescout/librarian.db` is a 0-byte stub. A write flip must be scoped, or it breaks every other repository on the machine.
- **`append_entry` is load-bearing** (**checked**, `codescout box residuals measure-usage --dry-run`, 14 days to 2026-11-22, this machine only): 212 MCP and 12 door calls, on 9 flat trackers. The re-scout's "11" came from the audit log, which undercounts. 27 of the 50 flat trackers with `entry_prefix` have commits since 2026-10-23; 23 are dormant. Other write actions in the window: `event_create` 42+3, `update_entry` 8, `augment` 3+1, `link` 2.
- **Events** (**checked**): 13,285 rows; `field_patch` is 12,954 of them (written by every `doc update` body change). The typed events (note, worktree_fork/merge, reviewed, verdict, superseded_by, ...) are 331. Some sit on box entries (15 notes on 11 residuals entries).
- **Every write action resolves its key from old-catalog rows** on integration (`cite_text.rs:249`, `KeyUse::Write`, **checked**). None of the nine door actions is file-only end to end. Derived reads still read events, links and params from the old catalog through `old_id`.
- **experiments added old-catalog code** (**checked**): `lifecycle_anchors.rs:101` writes a row (`upsert_and_mint_slug`, called for decision anchors); `cli/boxes/end.rs:38` reads rows and events; `events::has_kind("superseded_by")` feeds freshness in `get`, `state_at`, `workspace_state_at`.
- **Box writes refuse a linked worktree** on experiments (`linked_worktree`, `src/memory/intent/boxes.rs`, **checked**). Its doc comment names the reason: `doc` resolves a box key to the main checkout's files. E6a removes that reason.
- **E7's key rewrite is built** on experiments (`mv.rs:194` `rewrite_key_citations`, using `tracker_migration::rewrite`, **checked**). It arrives with the merge. `refile` still has one production caller (`mv.rs:722`). The overlay and the guard are unchanged on both trees.
- **E8 is larger**: `trackers.rs:30-31` also imports `derived::diff::NoOldRowsUnderRoot` and `derived::old_catalog::resolve_old_catalog` (**checked**), so those two files cannot go in a catalog-tail slice. `status` still reads old-catalog progress rows, and umbrella/all semantic search still uses the old vectors, so the catalog cannot go before both move.
- Tracker migration: 83 flat files under `docs/trackers/*.md`, 7 boxes. Unchanged.

## Decisions the operator must make

The controller proposed ten decisions with options and picks on 2026-11-22; the operator accepted every pick ("ok, go"). They are recorded below.

## Decisions

- **2026-11-22, operator accepted all picks D1 to D10:**
  - **D1.** Merge `experiments` into integration now, before the E6 plan. The merge is gated whole before integration moves.
  - **D2.** A small **E5c** comes before E6: umbrella/all semantic search and `status` read the derived index, and the Qdrant dimension-change bug is fixed.
  - **D3.** The E6 write flip applies only to opted-in checkouts. The machine-wide catalog keeps serving the repositories that did not opt in.
  - **D4.** Stop writing `field_patch` events. Typed events stay in the catalog until a file home is designed.
  - **D5.** Keep `append_entry`. It allocates the next id from the file (`max(frontmatter mark, body max) + 1`) under a file lock, and `entry_reservation` goes. Migrating the flat trackers is not a prerequisite (closes re-scout question 3).
  - **D6.** First slice: `event_create` refuses a document that is not single-writer. A file home for events on shared documents is designed later (closes re-scout question 4 for now).
  - **D7.** One E6 plan, two gated slices. E6a: the door (`create`, `update`, `delete`), a write-key resolver over the derived index with the file-on-disk refusal, D4, removal of the box linked-worktree refusal, and porting `write_anchors` (and dropping `catalog_counts` of `box end`). E6b: `append_entry`, `event_create`, `link`, `augment`, `update_entry`, the catalog-only doctor checks, the old-indexer stop. E6a is built first.
  - **D8.** E7 splits in three: E7a move (the key rewrite arrives with the merge; the `refile` call goes after E6a; the trait stays until E8a), E7b overlay (after E6), E7c guard (after E6 and E8a).
  - **D9.** E8 splits in three: E8a catalog tail, E8b move the tracker CLI's cutover dependencies into `tracker_migration/` (`CodeRefs`, `Class`/`Status`, `load_and_plan`, `CommonArgs`, `NoOldRowsUnderRoot`, `resolve_old_catalog`, testkit), E8c delete the cutover after the tracker migration (closes re-scout question 2).
  - **D10.** The claude-plugins skills that assume catalog behaviour (reconnaissance, tracker-hygiene, spec-drift) change in the same release as E6b.
- **Next batch:** the merge (D1), then E5c (D2), then one E6 plan (D7) with E6a built first.
- **2026-11-24, operator, after E6b landed (experiments `40cb8c421`):**
  - **D11.** Derived index only; backward compatibility is not a goal. It replaces D3. The old catalog stays only as the source of a one-time migration, and goes when the migration is done. With it go the old arm of every write, the opt-in gate (`derived_writes_open`), the rollback switch (`CODESCOUT_DERIVED_WRITES=0`) and the opt-in test. E7 and E8a become one series: a file home for typed state (params, typed events, typed links, written entry citations), every verb on the derived index (`move`, `rekey_prefix`, `gather`, `graft`, the overlay and the guard included), a migration from the catalog, then deletion. The same decision was taken for the batched-worktree slice of session codescout-33 the same day.
  - **Measured 2026-11-24** (read-only census of `~/.local/share/librarian/catalog.db`, 550 MB, grouped by git root): 70 git roots hold rows, and 341 rows sit under no git root; rows and the 6,954 scan citations and 7,236 `cites` links are rebuilt from the files. State with no file source, machine-wide: 118 augmentations (52 with an entry collection, 101 with params); 181 typed events (note 138, reviewed 17, verdict 13, superseded_by 7, status_change 3, external_signal 2, intent 1); 65 typed links (relates_to 13, tracks 12, implements 10, supersedes 6, references 6, 18 of other relations); 13 written entry citations. The overlay's own state (108 `worktree_fork`, 51 `worktree_merge`, 55 `worktree_of`) is dropped, not migrated. Script: the session scratchpad `catalog_by_repo.py`; the counts are the migration's size, not a cost estimate.
