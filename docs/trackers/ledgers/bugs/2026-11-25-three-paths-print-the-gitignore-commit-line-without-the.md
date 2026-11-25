---
kind: entry
status: fixed
title: Three paths print the .gitignore commit line without the dirty warning, and a split promote whose close fails names no entries
anchors:
- src/cli/boxes/new.rs sha256:ea4a77cfe708053a0b778e9db4e71492732ddef09963f041afff27f2d1d6e8f0
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
The dirty root `.gitignore` warning (fixed in 68b5be1f9, eol compare fixed in e032f9229) covers box new, the skeleton and `add`/`edit --attach --hidden`. These paths still print or commit `.gitignore` with no warning:
- `with_gitignore_note` in `src/cli/boxes/files.rs`: the add/edit `--hidden` refusal hint prints the `.gitignore` git line.
- The branch "added the line but git still does not ignore" in `files.rs`, which sends `.gitignore` into box new's `also_commit` (`src/cli/boxes/new.rs:889`).
- `promote` and `end` (bug 2026-11-25-promote-and-end-print-the-gitignore-commit-line-without-the, still open).

Also: `close_failed` in `src/cli/boxes/promote.rs` prints only the close command, so a split promote whose close fails names no index entry and no children. This predates the split fix.

## Fix
Call the same `gitignore_has_other_changes` check at each path. Print the children in `close_failed` like `answer` does.

## Resume
Start with the two `files.rs` paths, one test each.

## Fix provenance

- **SHA:** `fe00a97b1733559b0df901401cbdec34321ff3c8` (`experiments`)
- **patch-id:** `4d5b4fad6b00dfd241b6d5d8cf5a63f5755417e3`

## Closed

with_gitignore_note and the override branch of ignore_hidden (the also_commit note of box new) now warn through files::gitignore_dirty. The entry was wrong in one point: close_failed did name the index entry in its reason; it lacked the split parts, now named. promote/end warning is the other bug. Fixed in fe00a97b1.
