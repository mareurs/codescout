---
kind: entry
status: fixed
title: add --attach labels an untracked unchanged file (committed) (unchanged)
anchors:
- src/cli/boxes/write.rs sha256:0045494dee964d5268ff225ea3dbc5e6f2869c58ef8f53d907d5a7ba68bc40f4
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
An attach of a file that is already in the destination with the same bytes is labelled `(committed) (unchanged)` even when git does not track it. Also: `--attach` followed by a flag takes the flag as the file, and a batched box with no session id prints a separate git line for the files. Found by the Task 5 review.

## Fix
Label by git state. Refuse a flag as the file name.

## Resume
Test untracked-and-identical first.

## Fix provenance

- **SHA:** `d0826b6d04a86c3b6093a02380f05c4a796e7208` (`experiments`)
- **patch-id:** `4ea057e9dc1b25ae6ed61fe456101285a55767f2`

## Closed

Fixed in d0826b6d0: unchanged now means git tracks the file, so an untracked file of the same bytes is copied again, labelled (committed) and named in the git line (test attach_of_an_untracked_file_of_the_same_bytes_is_not_unchanged). The flag-as-file half was already fixed on HEAD (attach_arg; tests add_attach_followed_by_a_flag_has_no_value_and_the_flag_is_read and an_attach_whose_value_is_the_next_flag_has_no_value_and_the_flag_is_read). Not done: the separate git line for files in a batched box without a session id.
