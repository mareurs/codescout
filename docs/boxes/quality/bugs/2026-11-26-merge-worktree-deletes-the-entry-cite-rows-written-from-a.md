---
kind: entry
status: fixed
title: merge_worktree deletes the entry_cite rows written from a worktree instead of folding them into the main row
anchors:
- src/librarian/tools/merge_worktree.rs sha256:aad06b05447c9c3dde1c117037134fceb106dd69f3caf7985402cc6cc3eed0b7
- src/librarian/catalog/mod.rs sha256:0f8df3883d0a51469770f1fe18d42872b82e18ac10890726417288e8b1860c01
closed: 2026-11-27
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-27 open -> landed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-11-27 landed -> fixed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
status_since: 2026-11-27
---

## Summary
An `append_entry` with a cite, run in a linked worktree on an entry whose main checkout holds a row, forks a shadow row through `ensure_old_row` and writes its `entry_cite` rows on the shadow's slug. `merge_worktree` then deletes the shadow row, and the cite rows cascade-delete with it. They are not folded into the main row, so the cites vanish at the merge. Found in E7c-1 Task 8; the manual and guides now state the loss. The behaviour is not new in E7c-1: the base of that branch (`0b4e57698`) forked a shadow through `resolve_write_target` and cited on it in `append_entry.rs`, too. Cross-repo hex cites and links were already accepted as a D11 consequence (E7c-1 ruling P5); this one is a cite written inside the same repository.

## Symptom
After `merge_worktree`, the main row has no `entry_cite` rows for the entries that were cited from the worktree.

## Reproduction
The implementer's throwaway test (not committed): append an entry with a cite in a linked worktree, count `entry_cite` rows (1), run `merge_worktree`, count again (0, and none on main). Opus review read the code and agrees: src/librarian/tools/merge_worktree.rs:522 (`DELETE FROM artifact WHERE id=?1` for the shadow) and src/librarian/catalog/mod.rs:335-336 (`entry_cite.src_slug ... REFERENCES artifact(slug) ON DELETE CASCADE`, with `foreign_keys = ON` at :784 and :797). `repoint_history` (catalog/graft.rs:235-) never touches `entry_cite`. Base commit of the check: `ce4b70347` on feat/e7b2-params-refusal-20261125.

## Root cause
The merge folds history, links and events of the shadow into the main row and then deletes the shadow; it has no step for `entry_cite`, and the cascade removes them.

## Evidence
See Reproduction. The statement in the manual is in docs/manual/src/concepts/artifact-cutover.md, entry-citations.md and src/prompts/guides/librarian.md.

## Fix
Re-key the shadow's `entry_cite` rows to the main row's slug in `merge_worktree` before the delete (the same way `repoint_history` re-keys history), with a test that counts the rows after the merge. E8 removes the old catalog; if the cites then live in the index, close this entry with that.

## Tests added
None.

## Resume
Decide whether to fix in the old catalog (small) or leave until E8 retires the table.

## Fix provenance

- **SHA:** `c887aee9bd4ee0a39d13262eeff68983cb0c96c1` (`experiments`)
- **patch-id:** `fdf6d949e095294550f4e8873af93f0c5679c58d`

## Closed

Cause removed, not patched: E7d deleted the merge_worktree action (c887aee9b, 2026-11-27), and ensure_old_row no longer forks a shadow row for a worktree session (the row is its own, at the worktree path, and the main row is not changed). Verified on 2026-11-28 at HEAD: src/librarian/tools/merge_worktree.rs does not exist, and `codescout call doc '{"action":"merge_worktree"}'` answers "unknown action 'merge_worktree'". Regression test: merge_worktree_is_an_unknown_action (src/librarian/tools/librarian.rs:326), with no_guide_names_the_removed_overlay_verbs (src/prompts/mod.rs:4224). The reproduction cannot run: its second step is the removed action.
