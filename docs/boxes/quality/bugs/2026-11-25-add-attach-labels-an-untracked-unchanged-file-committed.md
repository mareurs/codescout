---
kind: entry
status: open
title: add --attach labels an untracked unchanged file (committed) (unchanged)
anchors:
- src/cli/boxes/write.rs sha256:0045494dee964d5268ff225ea3dbc5e6f2869c58ef8f53d907d5a7ba68bc40f4
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
An attach of a file that is already in the destination with the same bytes is labelled `(committed) (unchanged)` even when git does not track it. Also: `--attach` followed by a flag takes the flag as the file, and a batched box with no session id prints a separate git line for the files. Found by the Task 5 review.

## Fix
Label by git state. Refuse a flag as the file name.

## Resume
Test untracked-and-identical first.
