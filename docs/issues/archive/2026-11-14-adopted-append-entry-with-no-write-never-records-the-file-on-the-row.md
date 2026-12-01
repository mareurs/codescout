---
id: '78082c94e2a56ac6'
kind: bug
status: fixed
title: 'BUG: an adopted append_entry call that writes nothing never records the file on the artifact row'
owners:
- marius
tags:
- cluster/unclassified
- librarian
closed: 2026-11-16
opened: 2026-11-14
severity: low
unverified: STANDING A failed commit that leaves the section on disk with the row behind it was built by hand in the fixture, not produced in practice. What doctor reports after the adopting call was not run.
---

# BUG: an adopted append_entry call that writes nothing never records the file on the artifact row

## Summary
On the `append_entry` params path, a retry can adopt a section that is already in the file. If the committed mark already covers that id, the call writes no file. In that branch `record_written_file` is never called, so the artifact row keeps the hash it had before the failed first call.

## Class fit
cluster/unclassified: a writer path that skips the step every other writer path takes (refresh the row's `file_sha256` and `file_mtime`). No existing class names a branch that was left out of a shared post-write step.

## Symptom (Effect)
After the adopting call the file holds the adopted section, but `artifact.file_sha256` describes the older bytes. `doctor` compares exactly that column with the file hash, so it should report `row_behind_file` until a `reindex`.

## Reproduction
Not reproduced. Read path in `src/librarian/catalog/augmentation.rs`, `append_entry`:
1. A first call writes the section and the mark in one file write (`write_entry_into_ledger`, which calls `record_written_file` inside the transaction), then the commit fails. The rollback takes the row refresh with it. The section stays on disk when the restore cannot run (`ForeignChange` or `Failed`).
2. The retry finds the section (`find_unrecorded_section`), so `adopted` is true. The mark is already on disk, so `committed_mark.is_none_or(|m| m < next)` is false.
3. The condition at line 1114, `if !adopted || committed_mark.is_none_or(|m| m < next)`, is false, so `write_entry_into_ledger` is not called and nothing else calls `record_written_file`.

The other adopted branch (mark below the adopted id) goes through `write_entry_into_ledger` and does record the file.

## Environment
experiments at fe5370c2f.

## Root cause
`record_written_file` is called from only one place on this path: the tail of `write_entry_into_ledger`. The no-write branch skips that function. The retry's transaction therefore never refreshes the row, even though the file differs from the row's hash because of the earlier failed call.

## Evidence
- `src/librarian/catalog/dual_write.rs` `record_written_file` doc: three writers refresh the row, and a rollback "takes the refresh with it and the row keeps describing whatever a failed commit restores".
- `src/librarian/catalog/augmentation.rs:1105-1126`: the comment says "no write when the mark already covers it".
- The Plan C1 review lists "no byte-level check of the no-write branch" among its deferred findings (Task 5, M7).

## Hypotheses tried
None. Found by the Plan C1 whole-branch review (N-1), read from the code.

## Fix

In `append_entry` (`src/librarian/catalog/augmentation.rs`), the adopted branch that writes no file now has an `else` that calls `record_written_file(&tx, artifact_id, path, doc)` with the text the call already read, inside the open transaction. This is the first option of the earlier text. If the row was already current, the call stores the same hash again.

The prose allocator, `allocate_entry_id_with_cites`, had the same gap: its `written = None` branch (an adopted section whose mark already covers it) also skipped the row refresh. It now calls `record_written_file` too, in the change below.

## Fix provenance

- **SHA:** `93e451271` (`experiments`)
- **patch-id:** `2e9248ef0e9f88ec72d91e33baffa4528be0e990`
- **SHA:** `d7b65abc7` (`experiments`, the prose no-write adoption)
- **patch-id:** `60ff0c8080287f1c4ea6c11b49053d3b14482af4`

## Fix provenance

- **SHA:** `93e451271` (`experiments`)
- **patch-id:** `2e9248ef0e9f88ec72d91e33baffa4528be0e990`

## Tests added

`a_params_adoption_that_writes_nothing_still_brings_the_row_up_to_the_file` in `src/librarian/catalog/augmentation.rs`. It makes the row stale (`file_sha256 = 'abc'`, `file_mtime = 1`), runs the adopting retry, checks that the file is unchanged, and calls `assert_row_describes_file`. Measured 2026-11-16: before the fix it failed with the row still at `abc`; after it, it passes, and so do the 534 `librarian::catalog` and 139 `librarian::tools::append_entry` tests. Clippy with `-D warnings` is clean. The state after a real failed commit was built by hand in the fixture, not produced by a failing commit.

## Workarounds
`librarian(action="reindex")` refreshes the row.

## Resume

Fixed by `93e451271`. The full `./scripts/gate.sh` has not run on the fix. Archive after a green gate.

## References
- `src/librarian/catalog/augmentation.rs` (`append_entry`, line 1114)
- `src/librarian/catalog/dual_write.rs` (`record_written_file`, `write_entry_into_ledger`, `RetryRule::Adopts`)
- `docs/research/2026-11-13-artifact-identity-plan-c1-execution-state.md`
