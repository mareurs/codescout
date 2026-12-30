---
kind: entry
status: wontfix
title: '[memory-key-isolation] A split memory project cannot decline the copy of older facts'
closed: 2026-12-30
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> wontfix codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

**Handed off from:** `memory-key-isolation` (`87efd9c4-9990-43f8-93db-00e3c684a59e`, `2026-12-29-a-split-memory-project-cannot-decline-the-copy-of-older`)

`migrate-memories --in-place` copies every fact from before the split (preferences only named), because a fact does not say which project wrote it. The note in recall and in `index --verify` stays until the copy ran; a project without facts of its own must copy and then forget.
**Next step:** decide whether the copy needs a flag, or a way to say "none of these are mine". Recommendation: leave it until a real case appears; on the one measured machine the only name with points of two projects has no facts.
**Stops it:** the operator's choice of the design allowed the copy with a dry-run list; a flag is a new surface.

**Promoted from:** scratch box of session 9bb52739-139c-415c-b94d-93334dcc2d2c, entry 2026-12-29-memory-key-isolation-a-split-memory-project-cannot-decline

## Closed

Operator, 2026-12-30: a flag is a new surface and no real case is known. Reopen when a project meets it.
