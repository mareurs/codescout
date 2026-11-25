---
kind: entry
status: open
title: A body that mentions a dead id on purpose is refused by the dead-artifact-ids commit guard of the repository it moves to
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
status_since: 2026-11-25
---

**What happened:** An entry of claude-plugins names a dead 16-hex id on purpose: it is the lesson about a graft that deletes the old id. I copied it byte for byte into codescout. The codescout pre-commit guard `dead-artifact-ids` refused the commit with "this commit cites artifact ids nothing resolves". The same text passed in claude-plugins, because the id belonged to that repository's catalog. The guard accepts a mention inside a fenced block and refuses an inline one, backticks included.

**What I did:** I put the id in a fenced block in the codescout copy, staged that file again and committed. That body is the one copy that is not byte-identical to its source, and the commit message says so. The comparison before the delete found exactly that one difference.

**Worth keeping:** Before a body moves to another repository, fence every id that the text mentions as an id. Expect one expected difference when you compare the copy with the source.
