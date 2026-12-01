---
id: '07ebee9fd570c738'
kind: bug
status: fixed
title: 'BUG: doc(create) writes with a plain fs::write after an exists check, so a document that appears in between is overwritten'
owners:
- marius
tags:
- cluster/unclassified
- librarian
closed: 2026-11-16
opened: 2026-11-14
severity: low
unverified: STANDING How a Windows target behaves was not run. That two sessions ever hit the window was not established; the fix is proven by a test seam, not by a live race.
---

# BUG: doc(create) writes with a plain fs::write after an exists check, so a document that appears in between is overwritten

## Summary
`doc(action="create")` refuses a path that exists (`src/librarian/tools/create.rs:412`). It then writes the new document with `std::fs::write` (`src/librarian/tools/create.rs:569`). That call does not go through `atomic_write` or `write_catalogued_file`. A file that appears at the path after the check is truncated and replaced. The write itself is also not atomic.

## Class fit
cluster/unclassified: the writer sits outside the atomic write door that `write_catalogued_file` now uses (`atomic_write` in `src/util/fs.rs`). No existing class names a file writer that bypasses the door or that checks and then writes. This bug differs from [[2026-11-13-write-catalogued-file-truncates-in-place-so-a-failed-write-loses-the-ledger]]: that writer used the door and the door was weak. This writer never used the door, and it has a second weakness, a check-then-write race.

## Symptom (Effect)
Two sessions create the same `rel_path` at the same time. Both pass the exists check. The second `fs::write` truncates the first document and writes its own content. The first caller got `ok` and its document is gone. The same happens when a person or a tool writes the file in the window.
A failed write after the truncate leaves a short or empty file. `undo_failed_create` (`create.rs:330-339`) then calls `remove_file` on the path. It removes whatever is at the path, also a file that a concurrent writer put there.

## Reproduction
Not reproduced. Read path: `create::call` → `full.exists()` (L412) → catalog transaction (`upsert_and_mint_slug`, augmentation, registration) → `create_dir_all` + `std::fs::write(&full, &content)` (L567-569). The catalog work between the check and the write widens the window.

## Environment
Branch feat/atomic-write-door-20261114 at 346fd5e0b. Read during Task 3 of the atomic catalogued write door plan.

## Root cause
`create.rs:569` is a plain `std::fs::write`. It opens the path with truncate and without `create_new`. The exists check at `create.rs:412` is a separate call, so the two steps are not one operation. `create.rs:423` and `create.rs:432` refuse links and paths outside the repository, but they do not close the race.

## Fix

`write_new`'s `Plain` arm (`src/librarian/tools/create.rs`) now publishes the file inside the open catalog transaction with `crate::util::fs::write_new_utf8`, before `tx.commit()`:

- On `AlreadyExists` with the leaf still present, it returns `path exists:` and the dropped transaction rolls back. The winner's row is untouched.
- Any other write error rolls back too. The message now says `nothing was catalogued`.
- If `tx.commit()` fails after the publish, the call removes the file it made, with the catalog guard it already holds.
- `undo_failed_create` and its test are deleted. The old `failed_disk_write_reports_best_effort_cleanup_without_promising_rollback` test is replaced by `a_failed_disk_write_leaves_no_row_and_says_nothing_was_catalogued`.

Not changed: the `Exclusive` arm still uses `OpenOptions::create_new` and `write_all`. It cannot overwrite a file, so it is not this bug. It takes its row back on failure and removes no file, so a partial file can remain there.

## Fix provenance

- **SHA:** `4a8b2fcff` (`experiments`)
- **patch-id:** `e8f0270d7f75ee13a4b0f1c32bf1fae8a6b5e41f`


## Tests added

In `src/librarian/tools/create.rs` (module `tests`):

- `a_file_planted_after_the_check_is_refused_and_left_unchanged`: a file planted through `util::fs::set_before_publish` stays unchanged, the call returns `path exists:`, and no row or augmentation exists.
- `the_loser_of_a_race_does_not_touch_the_winners_row`: the winner's row is compared by title, `file_sha256` and `created_at`.
- `a_commit_failure_removes_the_file_this_call_published`: a deferred foreign-key tripwire makes only the commit fail.
- `a_failed_disk_write_leaves_no_row_and_says_nothing_was_catalogued`.

Measured 2026-11-16: with the publish swapped for `create_dir_all` plus `fs::write` and the `remove_file` removed, exactly the first three fail. The loser then replaces the file, overwrites the winner's row, and leaves the file after a failed commit. With the real code, the whole `librarian` suite passes (4084 passed, 0 failed) and clippy with `-D warnings` is clean. Windows was not run.

## Resume

Fixed by `4a8b2fcff`, built after `integration/identity-lifecycle-20261114` reached `experiments` as `7f801fddc`, so the base decision no longer applies. The full `./scripts/gate.sh` has not run on the fix. Archive after a green gate.

## References
- `src/librarian/tools/create.rs:412`, `src/librarian/tools/create.rs:569`, `src/librarian/tools/create.rs:330`
- `src/librarian/util.rs` (`write_catalogued_file`), `src/util/fs.rs` (`atomic_write`)
- [[2026-11-13-write-catalogued-file-truncates-in-place-so-a-failed-write-loses-the-ledger]] (the door itself)
