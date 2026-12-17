---
kind: entry
status: promoted
title: 'An index that is a view of the files'' frontmatter is not state: verify the view, then retire it'
closed: 2026-12-17
created: 2026-11-26
entry_kind: lesson
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> promoted codescout:post-release-d16'
status_since: 2026-12-17
---

**What happened (E7b-3 Task 8):** `docs/research/README.md` carried 15 params rows as the index of `docs/research/`. The sidecar prompt said each row is "a projection of one file's own frontmatter". A read-only comparison of the 15 rows with the frontmatter of the 15 files found 0 differences on five fields, and 92 of the 107 files in the folder had never been indexed. The refresh procedure was a params write, which codescout refuses.

**Rule:** before a params ledger moves, ask whether its rows are state or a view of something on disk. A view needs no move. Compare it once, read-only; if it matches, retire it and let the files be the index. Moving a view into a box would only create a second copy to keep in step.

## Closed

**Promoted to:** claude-plugins:codescout-companion/skills/box-layout/references/findings.md (commit `33c5abb1`)

A ledger whose rows only project file frontmatter is a view: compare once, then retire it.
