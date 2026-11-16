---
id: '75e128d67e85d17b'
kind: bug
status: fixed
title: 'BUG: merge_worktree renumbers an entry when the worktree file is refused and main''s file is absent'
owners:
- marius
tags:
- cluster/unclassified
- librarian
closed: 2026-11-16
opened: 2026-11-14
severity: low
unverified: STANDING That a real merge reaches this state (a shadow row whose main twin has no file on disk) was not established; the fix is proven on a hand-built scenario. Whether a refused worktree file in that state ever defines an id by heading was not established.
---

# BUG: merge_worktree renumbers an entry when the worktree file is refused and main's file is absent

## Summary
`renumbers_defined_by_heading` (`src/librarian/tools/merge_worktree.rs:542`) decides which renumbered ids a heading defines. When the worktree's shadow file is present but the read door refuses it, and main's file is not on disk, it returns an empty list. An empty list means nothing is held, so the merge renumbers the row. The function's own doc says it "fails closed" when the source cannot be read.

## Class fit
cluster/unclassified: a guard documented as failing closed that fails open in one corner. The "main file absent defines nothing" arm was written for a params-only ledger and also catches a source nobody could read.

## Symptom (Effect)
A worktree file that defines `F-n` by heading, which the door refuses (for example a symlink to a file outside the repository), plus a main file that is not on disk: the merge renumbers `F-n` in params. If the refused file does define it, the entry is split between params and markdown. No tool renumbers an entry in both stores afterwards.

## Reproduction
Not reproduced. Read path, `merge_worktree.rs` lines 582-586:
- `present` is true, so `source` is `None` (the door refused) and `unreadable_by` is `WorktreeFileRefused`.
- `door.text(&main_row.abs_path)` returns `ReadError::Io` with `NotFound`.
- The arm `(Vec::new(), unreadable_by)` returns no held ids, with `source = worktree_file_refused`.

Existing tests: `a_refused_shadow_file_never_falls_through_to_the_branch_tip` and `a_dangling_shadow_link_is_a_refused_file_not_an_absent_one` both have main's file present. No test has a refused worktree file and an absent main file.

## Environment
experiments at fe5370c2f.

## Root cause
The `NotFound` arm for main's file assumes that no main file means no heading to protect ("a params-only ledger merges as before"). That holds when the worktree source was read. When the source was not read, an absent main file is not evidence that the ids are undefined.

## Evidence
- Doc comment on `renumbers_defined_by_heading`: "FAILS CLOSED when the source cannot be read ... A main file that is not on disk defines nothing, so a params-only ledger merges as before."
- The Plan C1 review recorded this as a deferred finding under Task 4: "a present worktree file the door refuses plus a missing main file lets the renumber proceed (same as old code)".

## Hypotheses tried
None. Found by the Plan C1 whole-branch review (N-3), read from the code.

## Fix

In `renumbers_defined_by_heading` (`src/librarian/tools/merge_worktree.rs`), the `NotFound` arm for main's file now checks why the source gave no text. If the source was present and refused (`WorktreeFileRefused`), it returns every renumbered id (`remap.keys()`) with `DecidedBy::Unreadable`, so the merge skips the row and says neither file could be read. For an absent source (no shadow file) the arm still returns the empty list, so a params-only ledger merges as before. The doc comment says so.

## Fix provenance

- **SHA:** `71d93d4b6` (`experiments`)
- **patch-id:** `cde51cbcc8fd21789157d3f175c9c86f30c373da`

## Tests added

`a_refused_shadow_file_and_an_absent_main_file_hold_every_id` in `src/librarian/tools/merge_worktree.rs`: the shadow file is a dangling link (refused), main's file is removed, and the merge must skip the row with `source` `unreadable`. Measured 2026-11-16: before the fix it failed because the merge went through and renumbered `F-2` to `F-3`; after it, it passes with the 17 other `merge_worktree` tests, including `an_unreadable_source_with_no_heading_in_main_still_renumbers`. Clippy with `-D warnings` is clean.

## Workarounds
Before a merge, make the worktree's file a readable regular file inside the repository.

## Resume

Fixed by `71d93d4b6`. The full `./scripts/gate.sh` has not run on the fix. Archive after a green gate.

## References
- `src/librarian/tools/merge_worktree.rs` (`renumbers_defined_by_heading`, `DecidedBy`)
- `docs/research/2026-11-13-artifact-identity-plan-c1-execution-state.md`
