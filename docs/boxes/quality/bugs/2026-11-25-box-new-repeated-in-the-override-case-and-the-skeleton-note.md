---
kind: entry
status: fixed
title: box new repeated in the override case, and the skeleton note filter reads a string
anchors:
- src/cli/boxes/skeleton.rs sha256:57a074f60adcc5f0c0982dd3145dc1df83f9d294fe42f65a4d2dcc0dc4ae7cd3
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
`skeleton.rs:178` forwards notes with `n.contains(".hidden/")`. A typed field on `Made` would not break when a note text changes. The subfolder-override note names a wrong cause for a symlinked `.gitignore`. A repeated `box new` in the override case repeats the note. Found by the Task 4 review.

## Fix
Add a typed `hidden_note` field to `Made`. Name the symlink case.

## Resume
Start with the typed field, then the two note cases.

## Fix provenance

- **SHA:** `39261602ea11c0f0fa7eea0d59da6f0f85b5082f` (`experiments`)
- **patch-id:** `1293416dbde979f7d5382f48c6453dc74c40af5e`

## Closed

Fixed in 39261602e: `Made` has a typed `hidden_note`; the skeleton step forwards it (test ensure_forwards_the_hidden_note_by_its_field_and_no_other_note) instead of filtering notes that contain ".hidden/". The claim that a repeated `box new` repeats the note in the override case is wrong on HEAD: the second call finds the line in .gitignore and says nothing (pinned by a_second_ignore_hidden_in_the_override_case_is_silent). Left unchanged: the override note names a subfolder .gitignore as the cause even when the root .gitignore is a symlink; naming that case needs a design choice about what to detect.
