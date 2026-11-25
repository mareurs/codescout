---
kind: entry
status: open
title: 'Minors of the gitignore warning fixes: warning order, an end test with no clean-case check, untested CR read fallback'
anchors:
- src/cli/boxes/files.rs sha256:06d6bab4567c288a5dfc69a172ca4be275fec527028ce312fc7edc2aacc26c9f
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
Minors found by the review of 7f260142e, fe00a97b1 and 5ef71e285.
- `with_gitignore_note` (files.rs) puts GITIGNORE_DIRTY after the commit line, while the note form puts it before; the warning says "read git diff HEAD -- .gitignore first" but appears after the line it warns about.
- `end.rs:1673` only asserts that the output contains `HIDDEN_ADDED`, so a warning that always fires would pass; promote has an exact-lines control, end has none.
- The CR-blob branch (files.rs ~117-119) has a `map_or(true, ...)` read-failure fallback with no test. It reads the blob from HEAD, but `git add` checks the index, so a staged CR edit of `.gitignore` could diverge (very narrow).
- Under an explicit `text` attribute (not `auto`), `git add` renormalizes a CRLF blob; old and new compare both call the file clean while the commit carries a renormalization.

## Fix
Print the warning before the commit line. Add an exact-lines clean-case test to end. Test the read-failure fallback.

## Resume
Start with the order of the two lines, then the end test.
