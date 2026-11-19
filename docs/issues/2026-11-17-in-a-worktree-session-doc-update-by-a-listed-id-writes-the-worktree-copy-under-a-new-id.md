---
id: '8d0adef5ebe01b78'
kind: bug
status: open
title: 'BUG: in a worktree session, doc(find) lists the main checkout''s ids and doc(update) with those ids writes to the worktree''s copy under a new id'
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
- worktree
- librarian
opened: 2026-11-17
severity: medium
unverified: 'CLEARED 2026-11-19 for the root cause: the shadow-row write is the worktree overlay working as designed (see Root cause). Still unverified: the new `requested_id` and `abs_path` fields were checked by a unit test only, not live in a worktree session; `update_entry`, `append_entry`, `link` and `augment` were not checked.'
---

# BUG: in a worktree session, doc(find) lists the main checkout's ids and doc(update) with those ids writes to the worktree's copy under a new id

## Summary

With a git worktree as the active project, `doc(action="find")` returned rows whose `abs_path` is in the main checkout and whose ids are the main checkout's. `doc(action="update", id=<that id>)` then answered with a different id and changed the file in the worktree, not the file in the main checkout. The caller is told neither. Seen 19 times in a row on 2026-11-17, on build `60382d8d6`.

## Class fit

A row is listed under the main checkout's path and id, and the write that follows resolves the same id to a different row, the worktree's twin. The identifier names one document in the read and another in the write, so the id is correct in one frame and published under a name that states another.

## Symptom (Effect)

Active project: `.worktrees/albert-fixes-20261117` (a worktree of this repository, on a branch ahead of `experiments`).

```
doc(action="find", filter={"rel_path": {"contains": "ledgers/albert-feedback/2026-11-17-"}})
-> id "10db2ff7c2691177", abs_path "<main checkout>/docs/trackers/ledgers/albert-feedback/2026-11-17-tree-answers-…md"
doc(action="update", id="10db2ff7c2691177", patch={body_edits: [...]})
-> {"id": "0054e60b17e23378", "updated": true}          (a different id; no "wrote_to")
git status in the main checkout: unchanged
git status in the worktree: the same file is modified
```

The same happened for 10 bug files (ids from an earlier `find`) and 9 ledger entries. In the main-checkout session the same call answered with the same id and a `wrote_to` field.

## Reproduction

19/19 on `60382d8d6` in one session. Not tried with a fresh checkout or with another repository.

## Environment

Linux, Claude Code, the codescout repository, an active project that is a git worktree (`topology: inherited`, no `.codescout/workspace.toml`).

## Root cause

Read on 2026-11-19 (commit `2ab2be97d`). `update::call` in `src/librarian/tools/update.rs` runs `resolve_write_target` (`src/librarian/tools/worktree.rs`, about lines 239-315). It forks a main-checkout row into a shadow row at the worktree path and returns the shadow's id, so the write goes to the worktree copy. This is the worktree overlay working as designed. The defect was only that the answer carried the swapped id and said nothing about the swap or the file written.

## Evidence

- The 19 update answers, each with an id that differs from the id passed.
- `git status` in both checkouts after the calls: all 19 files modified in the worktree, none in the main checkout.
- Related: `docs/issues/2026-11-17-find-more-in-scope-undercounts-by-the-main-twins-before-the-offset-in-a-worktree-session.md`, `docs/issues/2026-11-17-find-hints-hidden-archived-more-in-repo-and-more-in-umbrella-still-count-main-twins-in-a-worktree-session.md`, and the memory `worktree-merge-catalog-reconciliation`.

## Hypotheses tried

None.

## Workarounds

Compare the id in the answer with the id passed. After a doc write in a worktree session, run `git status` in the checkout you meant to change. Or activate the main checkout before writing, and write there.

## Resume

Done in `2ab2be97d` (code, unit-tested): `doc(update)` now answers with `requested_id` (the id passed) and `abs_path` (the file written) when resolution changed the id; an update that needs no fork carries neither. Test: `an_update_by_a_main_id_names_the_worktree_row_it_wrote` (`src/librarian/tools/update_worktree_target_tests.rs`), RED first.

Done in `16db23d52` (code, unit-tested; verified live 2026-11-19): the dispatcher's write actions `update_entry`, `augment` and `link` (and `append_entry`, which the worktree overlay refuses on a main ledger, see `get_guide("librarian")` § Worktree overlay) answer with `requested_id` when the write landed on a shadow row, beside the `abs_path` they already carried. Test: `src/librarian/tools/artifact_requested_id_tests.rs`. Live: in a worktree session, `doc(link, src_id=<main id>, dst_id=..., rel="implements")` answered `requested_id` with the main id and the worktree's path; the probe worktree was abandoned and removed afterwards.

Open: (1) `rekey_prefix` and `event_create` also resolve through `resolve_write_target` and are not in `write_target_id`, so they carry neither field (`rekey_prefix` answers `artifact_id` with the shadow id); adding them changes guide routing, which `write_target_id`'s tests pin, so it needs its own decision; (2) the listing still shows main-checkout ids in a worktree session; (3) the tool description and the manual do not name `requested_id`; (4) `update_entry` was unit-tested only, not run live. The bug stays open until (1) and (2) are settled.

## References

- Found while updating the albert-feedback trackers on 2026-11-17 (ledger `albert-feedback`).
