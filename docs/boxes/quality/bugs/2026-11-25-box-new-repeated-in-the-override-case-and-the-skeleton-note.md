---
kind: entry
status: open
title: box new repeated in the override case, and the skeleton note filter reads a string
anchors:
- src/cli/boxes/skeleton.rs sha256:57a074f60adcc5f0c0982dd3145dc1df83f9d294fe42f65a4d2dcc0dc4ae7cd3
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
`skeleton.rs:178` forwards notes with `n.contains(".hidden/")`. A typed field on `Made` would not break when a note text changes. The subfolder-override note names a wrong cause for a symlinked `.gitignore`. A repeated `box new` in the override case repeats the note. Found by the Task 4 review.

## Fix
Add a typed `hidden_note` field to `Made`. Name the symlink case.

## Resume
Start with the typed field, then the two note cases.
