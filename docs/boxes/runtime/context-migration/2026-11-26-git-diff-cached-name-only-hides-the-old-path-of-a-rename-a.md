---
kind: entry
status: promoted
title: 'git diff --cached --name-only hides the old path of a rename: a pathspec commit then misses the deletion'
closed: 2026-12-17
created: 2026-11-26
entry_kind: lesson
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> promoted codescout:post-release-d16'
status_since: 2026-12-17
---

**What happened (E7b-3 Task 6):** the new research note was 905 lines copied verbatim from the tracker it replaced, so git detected the deletion of the tracker and the creation of the note as one rename. `git diff --cached --name-only` printed the new path only, so the path list I built for `git commit -- <paths>` had 6 names, not 7. The commit went through without the deletion; the tracker stayed in `HEAD` until a second commit.

**Rule:** build the path list of a pathspec commit with `git diff --cached --name-only --no-renames`, and check that `git ls-tree HEAD <old path>` is empty afterwards.

## Closed

**Promoted to:** docs/conventions/shared-checkout-commit-sequence.md
