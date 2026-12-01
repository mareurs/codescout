---
kind: entry
status: duplicate
title: 'code-mode: edit() batch form reports ''failed after 0 were applied'' although edit 1 was written'
tags:
- codemode
closed: 2026-12-01
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:anonymous'
- '2026-12-01 inbox -> duplicate codescout:anonymous'
severity: low
status_since: 2026-12-01
tool: codemode
---

**What happened:** A batch `edit(path, [[a,b],[c,d]])` threw a failure naming 0 applied. The file already held the first edit. A retry then found the anchor gone.

**Worth keeping:** Report the true applied count, or write nothing on a failed batch.

## Closed

Moved to the Code Mode box of claude-plugins: codemode/issues 2026-12-01-edit-batch-form-reports-failed-after-0-were-applied-although.
