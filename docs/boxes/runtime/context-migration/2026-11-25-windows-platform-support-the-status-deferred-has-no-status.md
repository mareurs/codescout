---
kind: entry
status: done
title: 'windows-platform-support: the status deferred has no status in the issues template'
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (measured 2026-11-25):** the 37 rows of `windows-platform-support` carry the statuses `fixed` (25), `mitigated` (8), `open` (3) and `deferred` (1). The built-in template `src/cli/boxes/templates/issues/readme.md` has `open`, `taken`, `investigating`, `zombie`, `fixed`, `mitigated`, `wontfix` and `superseded`. `deferred` is none of them, and the rows have no `severity`.

**Expected:** a status of the source has a status in the box, or the plan says which one it takes.

**Open:** the plan proposes `open` for the one deferred row, with its deferral reason kept in the entry body. The operator decides (the other way is a copy of the template with a `deferred` status).

## Closed

Swept 2026-12-17. The move is done: docs/boxes/quality/windows holds the entries. The template has no deferred status, and the deferred row took open.
